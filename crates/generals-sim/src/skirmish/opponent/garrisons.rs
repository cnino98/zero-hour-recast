//! Native team approach, garrison assignment and evacuation script actions.
use super::{AiCall, OpponentRules, State, map};
use crate::skirmish::{Skirmish, movement::distance_squared};

pub(super) fn action(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    team: usize,
) -> Option<()> {
    match call.name.as_str() {
        "TEAM_MOVE_TOWARDS_NEAREST_OBJECT_TYPE" => {
            approach(
                game,
                rules,
                state,
                team,
                &call.parameters.get(1)?.text,
                &call.parameters.get(2)?.text,
            )?;
        }
        "TEAM_GARRISON_NEAREST_BUILDING" => assign(game, state, team)?,
        "TEAM_EXIT_ALL" => {
            let members = native_members(game, state, team);
            for id in game.materialize_native_group(&members) {
                evacuate(game, id)?;
            }
        }
        "TEAM_EXIT_ALL_BUILDINGS" => {
            for id in native_members(game, state, team) {
                if game.entities[id].ai.registration.is_some() {
                    game.choose_locomotor_set(id, crate::skirmish::locomotor::set::NORMAL);
                    if let Some(host) = game.entities[id].contained_by() {
                        game.native_exit_from(
                            id,
                            host,
                            crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT,
                        );
                    }
                }
            }
        }
        _ => return None,
    }
    Some(())
}

fn evacuate(game: &mut Skirmish, id: usize) -> Option<()> {
    let actor = &game.entities[id];
    if actor.ai.registration.is_some() {
        if game.attack_kind(id, "AIRCRAFT") && actor.is_airborne_target() {
            // The represented move-and-evacuate virtual endpoint is ChinookAIUpdate.
            actor.chinook.as_ref()?;
            let mut goal = game.object_position(id);
            let ground = game.ground_height(actor.position);
            let layer = game
                .movement_terrain
                .get_highest_layer_for_destination(goal, ground, false);
            goal[2] = game.movement_layer_height(layer, actor.position);
            game.native_move_evacuate_from(
                id,
                goal,
                false,
                crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT,
            );
        } else {
            game.native_evacuate_from(id, crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT);
        }
    } else if game.attack_kind(id, "STRUCTURE") {
        for rider in game.passengers(id).to_vec() {
            if game.entities[rider].ai.registration.is_some() {
                game.native_exit_from(rider, id, crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT);
            }
        }
    }
    Some(())
}

fn native_members(game: &Skirmish, state: &State, team: usize) -> Vec<usize> {
    state.teams[team]
        .native_instance
        .map_or_else(Vec::new, |native| {
            game.team_membership.team_objects(native).to_vec()
        })
}

fn approach(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    team: usize,
    name: &str,
    region: &str,
) -> Option<()> {
    let Some(area) = map::area(rules, state, region) else {
        return Some(());
    };
    let members = native_members(game, state, team);
    let Some(&leader) = members.first() else {
        return Some(());
    };
    if !game.catalog.iter().any(|unit| unit.name == name) {
        // ObjectTypes lists are handled below without inventing a template for
        // missing authored units such as the Fire Base.
        return approach_list(game, rules, state, team, name, region);
    }
    let point = game.entities[leader].position;
    let map_object = members
        .iter()
        .copied()
        .find(|&id| game.entities[id].ai.registration.is_some())
        .or_else(|| members.last().copied())?;
    let target = nearest_type(
        game,
        point,
        name,
        area,
        game.entities[map_object].is_off_map(),
    );
    if let Some(target) = target {
        for id in members {
            if game.entities[id].ai.registration.is_none() {
                return Some(());
            }
            game.choose_locomotor_set(id, crate::skirmish::locomotor::set::NORMAL);
            game.native_move_to_object_from(
                id,
                target,
                crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT,
            );
        }
    }
    Some(())
}

fn approach_list(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    team: usize,
    name: &str,
    region: &str,
) -> Option<()> {
    let names = state.object_lists.get(name)?;
    let area = map::area(rules, state, region)?;
    let members = native_members(game, state, team);
    let leader = *members.first()?;
    let map_object = members
        .iter()
        .copied()
        .find(|&id| game.entities[id].ai.registration.is_some())
        .or_else(|| members.last().copied())?;
    let point = game.entities[leader].position;
    let best = names
        .iter()
        .filter_map(|name| {
            nearest_type(
                game,
                point,
                name,
                area,
                game.entities[map_object].is_off_map(),
            )
        })
        .min_by(|&left, &right| {
            distance_squared(point, game.entities[left].position)
                .total_cmp(&distance_squared(point, game.entities[right].position))
        });
    if let Some(id) = best {
        let template = game.catalog[game.entities[id].type_index].name.clone();
        approach(game, rules, state, team, &template, region)?;
    }
    Some(())
}

fn nearest_type(
    game: &Skirmish,
    point: [f32; 2],
    name: &str,
    area: &super::AiArea,
    off_map: bool,
) -> Option<usize> {
    let template = game.catalog.iter().find(|unit| unit.name == name)?;
    let mut best = None;
    let mut distance = 1.0e20_f32;
    for id in game.partition.outward_objects(point) {
        let actor = &game.entities[id];
        if actor.masked()
            || actor.is_off_map() != off_map
            || !template.equivalent_to(&game.catalog[actor.type_index])
            || !map::inside(area, actor.position)
        {
            continue;
        }
        let current = distance_squared(point, actor.position);
        if current < distance {
            distance = current;
            best = Some(id);
        }
    }
    best
}

fn assign(game: &mut Skirmish, state: &State, team: usize) -> Option<()> {
    let members = native_members(game, state, team);
    let Some(&leader) = members.first() else {
        return Some(());
    };
    let hacker = game.catalog[game.entities[leader].type_index]
        .kind_of
        .iter()
        .any(|kind| kind == "MONEY_HACKER");
    let point = game.object_position(leader);
    let mut targets = game
        .partition
        .outward_objects([point[0], point[1]])
        .into_iter()
        .filter(|&host| {
            if game.entities[host].is_off_map() != game.entities[leader].is_off_map() {
                return false;
            }
            if hacker {
                let actor = &game.entities[host];
                // The native Hacker branch replaces GarrisonableByPlayer with
                // a KindOf-only filter. AI_ENTER handles ownership/admission.
                !actor.masked()
                    && game.catalog[actor.type_index]
                        .kind_of
                        .iter()
                        .any(|kind| kind == "FS_INTERNET_CENTER")
            } else {
                garrisonable(game, state.owner, host)
            }
        })
        .map(|host| {
            let other = game.object_position(host);
            let delta = [
                other[0] - point[0],
                other[1] - point[1],
                other[2] - point[2],
            ];
            let y_squared = delta[1] * delta[1];
            let x_squared = delta[0] * delta[0];
            let z_squared = delta[2] * delta[2];
            let horizontal = x_squared + y_squared;
            (host, horizontal + z_squared)
        })
        .collect::<Vec<_>>();
    // SimpleObjectIterator prepends each result, then performs a stable merge sort.
    targets.reverse();
    targets.sort_by(|left, right| left.1.total_cmp(&right.1));
    let mut members = members.into_iter();
    for (host, _) in targets {
        let Some(contain) = &game.catalog[game.entities[host].type_index].contain else {
            continue;
        };
        let capacity = contain.capacity;
        let available = usize::try_from(capacity)
            .ok()?
            .saturating_sub(game.passengers(host).len());
        for _ in 0..available {
            let Some(id) = members.find(|&id| {
                let unit = &game.catalog[game.entities[id].type_index];
                game.entities[id].ai.registration.is_some()
                    && unit.kind_of.iter().any(|kind| kind == "INFANTRY")
                    && !unit.kind_of.iter().any(|kind| kind == "NO_GARRISON")
            }) else {
                return Some(());
            };
            // Source consumes this assignment even if AI_ENTER rejects damage,
            // capacity or another admission rule. Do not silently try another host.
            game.native_enter_from(id, host, crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT);
        }
    }
    Some(())
}

fn garrisonable(game: &Skirmish, owner: usize, host: usize) -> bool {
    let actor = &game.entities[host];
    let controller = game
        .team_membership
        .team_of(host)
        .map(|team| game.team_membership.team_owner(team));
    let neutral =
        controller.is_none_or(|target| !game.allied(owner, target) && !game.enemies(owner, target));
    !actor.is_effectively_dead()
        && !actor.masked()
        && game.is_garrison(host)
        && game.catalog[actor.type_index]
            .kind_of
            .iter()
            .any(|kind| kind == "STRUCTURE")
        && (controller == Some(owner) || (neutral && !actor.loaded()))
}

#[cfg(test)]
pub(super) mod tests;
