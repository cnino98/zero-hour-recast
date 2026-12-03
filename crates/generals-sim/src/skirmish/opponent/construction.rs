// AIPlayer supply-center/resource routing search radius padding.
const SUPPLY_CENTER_SEARCH_PADDING: f32 = 200.0;

use crate::skirmish::LOGIC_FRAMES_PER_SECOND;
// AIPlayer construction update retry cadence and accumulated timer ceiling.
const BUILD_RETRY_FRAMES: i32 = 60;
const MAX_ACCUMULATED_BUILD_FRAMES: f32 = 90.0;
use super::{Building, OpponentFaction, OpponentRules, State, adjusted_timer};
use crate::skirmish::{
    Kind, Order, Skirmish,
    movement::{bounding_radius, distance_squared},
};

pub(super) fn initial_buildings(
    game: &mut Skirmish,
    owner: usize,
    data: &OpponentFaction,
) -> Vec<Building> {
    // AISkirmishPlayer::adjustBuildList: RotateSkirmishBases=No still applies
    // the unconditional 3*pi/4 template-coordinate rotation; building angles stay unchanged.
    let origin = data
        .buildings
        .first()
        .map_or([0.0; 2], |entry| entry.position);
    let center = game
        .player_start(owner)
        .map_or([0.0; 2], |start| start.position);
    let (sin, cos) = (3.0 * std::f32::consts::FRAC_PI_4).sin_cos();
    let buildings = data
        .buildings
        .iter()
        .map(|entry| {
            let x = entry.position[0] - origin[0];
            let y = entry.position[1] - origin[1];
            let left = x * cos;
            let right = y * sin;
            let bottom = x * sin;
            let top = y * cos;
            let position = [left - right + center[0], bottom + top + center[1]];
            let object = game.entities.iter().position(|entity| {
                entity.owner == owner
                    && game.catalog[entity.type_index].name == entry.name
                    && game.catalog[entity.type_index].kind == Kind::CommandCenter
            });
            if let Some(id) = object {
                game.set_object_orientation(id, entry.angle);
            }
            Building {
                name: entry.name.clone(),
                position,
                angle: entry.angle,
                remaining: if entry.rebuilds < 0 {
                    entry.rebuilds
                } else {
                    entry.rebuilds + 1
                },
                automatic: entry.automatic,
                priority: false,
                object,
                destroyed_at: None,
                supply: None,
            }
        })
        .collect();
    // adjustBuildList changes the initial command center's source angle.
    game.rebuild_navigation();
    buildings
}

pub(super) fn request(state: &mut State, name: &str) {
    // AISkirmishPlayer::buildSpecificAIBuilding marks the first unbuilt, unqueued entry.
    if let Some(entry) = state
        .buildings
        .iter_mut()
        .find(|entry| entry.name == name && entry.object.is_none() && !entry.priority)
    {
        entry.priority = true;
        state.build_delay = 0;
    }
}

pub(super) fn update(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) {
    if state.enabled & 1 == 0 {
        return;
    }
    state.structure_timer = (state.structure_timer - 1.0).min(MAX_ACCUMULATED_BUILD_FRAMES);
    state.build_delay -= 1;
    if state.build_delay > 0 {
        return;
    }
    state.build_delay = BUILD_RETRY_FRAMES;
    if state.structure_timer > 0.0 {
        return;
    }
    maintain(game, state);
    let underpowered = game.players[state.owner].power < 0;
    let power_building = state.buildings.iter().filter_map(|b| b.object).any(|id| {
        game.entities[id].alive()
            && !game.entities[id].complete()
            && game.catalog[game.entities[id].type_index].kind == Kind::PowerPlant
    });
    let mut candidate = None;
    let mut power = None;
    for (index, entry) in state.buildings.iter().enumerate() {
        if entry.object.is_some()
            || entry.remaining == 0
            || entry.destroyed_at.is_some_and(|frame| {
                frame + u64::from(rules.rebuild_delay_seconds) * u64::from(LOGIC_FRAMES_PER_SECOND)
                    > game.tick
            })
        {
            continue;
        }
        let Some(type_index) = game.catalog.iter().position(|unit| unit.name == entry.name) else {
            continue;
        };
        if !safe(
            game,
            state.owner,
            type_index,
            entry.position,
            rules.supply_center_safe_radius,
        ) {
            continue;
        }
        if entry.priority && candidate.is_none_or(|old: usize| !state.buildings[old].priority) {
            candidate = Some(index);
        }
        if power.is_none()
            && game.catalog[type_index].kind == Kind::PowerPlant
            && (underpowered || entry.automatic)
        {
            power = Some(index);
        }
        if candidate.is_none() && entry.automatic {
            candidate = Some(index);
        }
    }
    if power.is_some() && !power_building {
        candidate = power;
    }
    if let Some(index) = candidate {
        let entry = &state.buildings[index];
        let Some(type_index) = game.catalog.iter().position(|unit| unit.name == entry.name) else {
            return;
        };
        let Some(worker) = find_builder(game, state.owner, entry.position, state.repair.worker)
        else {
            return;
        };
        if let Some(position) =
            build_position(game, worker, type_index, entry.position, entry.angle)
            && let Ok(id) = game.build_at_angle(worker, type_index, position, entry.angle, true)
        {
            let entry = &mut state.buildings[index];
            entry.object = Some(id);
            entry.destroyed_at = None;
            if entry.remaining > 0 {
                entry.remaining -= 1;
            }
            state.structure_timer = adjusted_timer(
                rules.structure_seconds,
                game.players[state.owner].cash,
                rules,
                true,
            );
        }
    }
}

fn maintain(game: &mut Skirmish, state: &mut State) {
    for entry in &mut state.buildings {
        if let Some(id) = entry.object {
            if !game.entities[id].alive() || game.entities[id].owner != state.owner {
                entry.object = None;
                entry.destroyed_at = Some(game.tick + 1);
            } else if !game.entities[id].complete() {
                let working = game
                    .entities
                    .iter()
                    .any(|entity| entity.alive() && entity.build_task_target() == Some(id));
                if !working
                    && let Some(worker) =
                        find_builder(game, state.owner, entry.position, state.repair.worker)
                {
                    let _ = game.resume_build(worker, id);
                }
            }
        }
    }
}
fn find_builder(
    game: &Skirmish,
    owner: usize,
    position: [f32; 2],
    repair_worker: Option<usize>,
) -> Option<usize> {
    game.entities
        .iter()
        .enumerate()
        .filter(|(id, e)| {
            Some(*id) != repair_worker
                && e.owner == owner
                && e.complete()
                && game.catalog[e.type_index].kind == Kind::Builder
                && e.build_task_target().is_none()
                && !matches!(
                    e.ai.order,
                    Order::Harvest(_) | Order::ReturnSupply | Order::Exit(_)
                )
        })
        .min_by(|(_, a), (_, b)| {
            distance_squared(a.position, position)
                .total_cmp(&distance_squared(b.position, position))
        })
        .map(|(id, _)| id)
}
fn safe(
    game: &Skirmish,
    owner: usize,
    type_index: usize,
    position: [f32; 2],
    safe_radius: f32,
) -> bool {
    // AIPlayer::isLocationSafe excludes allies AND neutral objects. Its range
    // and PartitionManager's FROM_BOUNDINGSPHERE_2D both use bounding circles.
    let radius = safe_radius + bounding_radius(&game.catalog[type_index].footprint(position, 0.0));
    !game.entities.iter().any(|e| {
        if !game.enemies(owner, e.owner) || !e.alive() {
            return false;
        }
        let unit = &game.catalog[e.type_index];
        if matches!(unit.kind, Kind::Builder | Kind::Harvester) {
            return false;
        }
        let other_radius = bounding_radius(&unit.footprint(e.position, e.facing));
        let distance = (distance_squared(e.position, position).sqrt() - other_radius).max(0.0);
        distance * distance < radius * radius
    })
}
fn build_position(
    game: &Skirmish,
    worker: usize,
    type_index: usize,
    position: [f32; 2],
    angle: f32,
) -> Option<[f32; 2]> {
    let valid = |point| {
        game.can_place_at_angle(type_index, point, angle, true)
            && game.build_site_reachable(worker, point)
    };
    if valid(position) {
        return Some(position);
    }
    // AIPlayer::buildStructureWithDozer skirmish branch: the increment inside
    // the original loop produces spans 20,60,...1180 and 20-unit edge spacing.
    for span in (20_u16..1200).step_by(40) {
        let half = f32::from(span) * 0.5;
        for vertical in [false, true] {
            for along in (10..=span).step_by(20) {
                let along = f32::from(along);
                let points = if vertical {
                    [
                        [position[0] - half, position[1] - half + along],
                        [position[0] + half, position[1] - half + along],
                    ]
                } else {
                    [
                        [position[0] - half + along, position[1] - half],
                        [position[0] - half + along, position[1] + half],
                    ]
                };
                for point in points {
                    if valid(point) {
                        return Some(point);
                    }
                }
            }
        }
    }
    None
}

pub(super) fn supply(game: &Skirmish, state: &mut State, name: &str, minimum: i32) {
    let Some(type_index) = game.catalog.iter().position(|unit| unit.name == name) else {
        state.report(&format!(
            "AI_PLAYER_BUILD_SUPPLY_CENTER: unknown template {name}"
        ));
        return;
    };
    let cash_generator = game.catalog[type_index]
        .kind_of
        .iter()
        .any(|kind| kind == "CASH_GENERATOR");
    let warehouse = find_supply(game, state, minimum).map(|index| game.supplies[index].object);
    // AIPlayer::buildBySupplies retains the last warehouse for defenses, even
    // when the new minimum-cash search selects another warehouse or finds none.
    let warehouse = if cash_generator {
        warehouse
    } else {
        state
            .current_warehouse
            .filter(|&id| game.entities[id].exists())
            .or(warehouse)
    };
    let Some(warehouse) = warehouse else {
        return;
    };
    let position = game.entities[warehouse].position;
    let center = if cash_generator {
        state.base_center
    } else {
        super::enemies::structure_center(game, state.enemy.unwrap_or(0))
    };
    let delta = [position[0] - center[0], position[1] - center[1]];
    let squared = delta.map(|value| value * value);
    let length = (squared[0] + squared[1]).sqrt();
    let radius = if cash_generator {
        30.0
    } else {
        game.object_radius(warehouse)
    };
    let point = if length > 0.0 {
        let offset = delta.map(|value| value / length * radius);
        [position[0] - offset[0], position[1] - offset[1]]
    } else {
        position
    };
    let angle = game.catalog[type_index].placement_angle;
    let point = supply_position(game, type_index, point, angle);
    // Player::addToPriorityBuildList prepends after the supply-placement scan.
    state.buildings.insert(
        0,
        Building {
            name: name.to_owned(),
            position: point,
            angle,
            remaining: 1,
            automatic: false,
            priority: true,
            object: None,
            destroyed_at: None,
            supply: None,
        },
    );
    state.current_warehouse = Some(warehouse);
    state.build_delay = 0;
}

pub(super) fn supply_safe(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &State,
    minimum: i32,
) -> bool {
    find_supply(game, state, minimum).is_none_or(|index| {
        let object = game.supplies[index].object;
        safe(
            game,
            state.owner,
            game.entities[object].type_index,
            game.entities[object].position,
            rules.supply_center_safe_radius,
        )
    })
}

fn find_supply(game: &Skirmish, state: &State, mut minimum: i32) -> Option<usize> {
    let center = state.base_center;
    let enemy = state
        .enemy
        .map(|owner| super::enemies::structure_center(game, owner));
    loop {
        let mut best = None;
        for object in (0..game.entities.len()).rev() {
            let actor = &game.entities[object];
            if !actor.exists()
                || !game.attack_kind(object, "STRUCTURE")
                || !game.attack_kind(object, "SUPPLY_SOURCE")
                || game.enemies(state.owner, actor.owner)
            {
                continue;
            }
            let Some((index, depot)) = game
                .supplies
                .iter()
                .enumerate()
                .find(|(_, depot)| depot.object == object)
            else {
                continue;
            };
            if i64::from(depot.boxes.saturating_mul(game.rules.supply_value)) < i64::from(minimum) {
                continue;
            }
            let mine = distance_squared(center, actor.position);
            // Native 0.4 is double; the right-hand 0.6f product rounds first.
            if enemy.is_some_and(|enemy| {
                f64::from(mine) * 0.4 > f64::from(distance_squared(enemy, actor.position) * 0.6)
            }) {
                continue;
            }
            let radius = SUPPLY_CENTER_SEARCH_PADDING + game.object_radius(object);
            if game.entities.iter().enumerate().any(|(id, entity)| {
                entity.exists()
                    && entity.owner == state.owner
                    && !entity.is_off_map()
                    && game.attack_kind(id, "CASH_GENERATOR")
                    && distance_squared(entity.position, actor.position).sqrt()
                        - game.object_radius(id)
                        < radius
            }) {
                continue;
            }
            if best
                .is_none_or(|old: usize| mine < distance_squared(center, game.supply_position(old)))
            {
                best = Some(index);
            }
        }
        if best.is_some() {
            return best;
        }
        minimum /= 2;
        if minimum <= 100 {
            return None;
        }
    }
}

fn supply_position(game: &Skirmish, type_index: usize, position: [f32; 2], angle: f32) -> [f32; 2] {
    // AIPlayer.cpp::buildBySupplies, lines 1929–2009: test NO_OBJECT_OVERLAP
    // first, then scan spans 0,20,...380 with 10-unit edges. The source's null
    // builder means CLEAR_PATH is inactive; terrain restrictions apply in the scan.
    if game.placement_objects_clear(type_index, position, angle, true) {
        return position;
    }
    for span in (0_u16..400).step_by(20) {
        let span = f32::from(span);
        let half = span / 2.0;
        let low = position.map(|value| value - half);
        for vertical in [false, true] {
            let axis = usize::from(vertical);
            let mut along = low[axis];
            loop {
                if !matches!(
                    along.partial_cmp(&(position[axis] + half)),
                    Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
                ) {
                    break;
                }
                // Native pairs add the full span to the already-rounded lower edge.
                let points = if vertical {
                    [[low[0], along], [low[0] + span, along]]
                } else {
                    [[along, low[1]], [along, low[1] + span]]
                };
                for point in points {
                    if game.can_place_at_angle(type_index, point, angle, true) {
                        return point;
                    }
                }
                along += 10.0;
            }
        }
    }
    // The original enqueues its initial candidate when the fine scan fails;
    // buildStructureWithDozer performs the later ordinary skirmish search.
    position
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision_geometry::Shape;

    #[test]
    fn supply_fitting_preserves_rounded_lower_edge_before_opposite_edge_addition() {
        use crate::skirmish::{Faction, Footprint};
        let mut game = crate::skirmish::tests::game();
        let mut defense = crate::skirmish::tests::fixture_type(Faction::Usa, Kind::Defense);
        defense.geometry.shape = Shape::Box;
        let type_index = game.catalog.len();
        game.catalog.push(defense);
        let position = [300.0, f32::from_bits(0x4148_af95)];
        game.layout.obstacles.push(Footprint {
            position,
            angle: 0.0,
            major: 200.0,
            minor: 30.0,
            shape: Shape::Box,
        });
        // BuildAssistant::isLocationClearOfObjects: the computer bib expands
        // the candidate's 25-unit half-width to 55 and the other box's minor
        // 30 by myExtraWidth 30: summed Y extent 115. Upper edges through
        // span 220 (dy 110) overlap; lower edges are off-map. Span 240 first
        // admits x=180. Native (12.542866706848145 -120)+240 rounds to
        // 0x43048afa; reassociated +120 rounds to 0x43048af9.
        let previous_lower = position[1] - 110.0;
        let previous_upper = previous_lower + 220.0;
        assert!(!game.can_place_at_angle(type_index, [190.0, previous_upper], 0.0, true));
        let reassociated = position[1] + 120.0;
        assert_eq!(reassociated.to_bits(), 0x4304_8af9);
        let point = supply_position(&game, type_index, position, 0.0);
        assert_eq!(point.map(f32::to_bits), [0x4334_0000, 0x4304_8afa]);
        assert_ne!(point[1].to_bits(), reassociated.to_bits());
        assert!(game.can_place_at_angle(type_index, point, 0.0, true));
    }

    #[test]
    fn construction_safety_ignores_neutral_and_allied_structures() {
        let mut game = crate::skirmish::tests::game();
        let factory = game.type_for(0, Kind::Factory).unwrap();
        let point = [300.0, 100.0];
        let object = game.spawn(factory, game.neutral_owner(), point, true);
        assert!(safe(&game, 0, factory, point, 10.0));
        game.entities[object].owner = 1;
        game.slots[0].team = Some(0);
        game.slots[1].team = Some(0);
        assert!(safe(&game, 0, factory, point, 10.0));
        game.slots[1].team = None;
        assert!(!safe(&game, 0, factory, point, 10.0));
    }

    #[test]
    fn safety_uses_both_box_bounding_circles_and_strict_source_radius() {
        let mut game = crate::skirmish::tests::game();
        let factory = game.type_for(0, Kind::Factory).unwrap();
        let tank = game.type_for(1, Kind::Tank).unwrap();
        game.catalog[factory].geometry.shape = Shape::Box;
        game.catalog[factory].geometry.major = 12.0;
        game.catalog[factory].geometry.minor = 5.0;
        game.catalog[tank].geometry.shape = Shape::Box;
        game.catalog[tank].geometry.major = 3.0;
        game.catalog[tank].geometry.minor = 4.0;
        let enemy = game.spawn(tank, 1, [328.0, 100.0], true);
        // Query circle13 + safe10 + enemy circle5: the exact28 boundary is safe.
        assert!(safe(&game, 0, factory, [300.0, 100.0], 10.0));
        game.entities[enemy].position[0] = 327.5;
        assert!(!safe(&game, 0, factory, [300.0, 100.0], 10.0));
    }
}
