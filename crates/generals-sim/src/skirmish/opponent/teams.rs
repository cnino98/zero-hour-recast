// AIPlayer production retry cadence and accumulated team timer ceiling.
const TEAM_RETRY_FRAMES: i32 = 60;
const MAX_ACCUMULATED_TEAM_FRAMES: f32 = 90.0;
use super::{
    AiCall, AiTeam, OpponentRules, State, Team, WorkOrder, adjusted_timer, collectors, garrisons,
    lifecycle, map, priorities, recruitment, scripts,
};
use crate::skirmish::Skirmish;

pub(super) fn update(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) {
    lifecycle::check_ready(game, rules, state);
    lifecycle::check_building(game, rules, state);
    schedule(game, rules, state);
    run_teams(game, rules, state);
}

fn schedule(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) {
    if state.enabled & 2 == 0 {
        return;
    }
    if state.team_timer > 0.0 {
        state.team_timer = (state.team_timer - 1.0).min(MAX_ACCUMULATED_TEAM_FRAMES);
        if state.team_timer <= 0.0 {
            state.team_delay = 0;
        }
    }
    state.team_delay -= 1;
    if state.team_delay > 0 {
        return;
    }
    collectors::queue(game, rules, state);
    queue_units(game, rules, state);
    if state.team_timer > 0.0 {
        state.team_delay = TEAM_RETRY_FRAMES;
        return;
    }
    let data = &rules.factions[state.faction];
    let mut choices = Vec::new();
    let mut priority = -99_999;
    for (index, template) in data.teams.iter().enumerate() {
        if template.units.is_empty()
            || state
                .teams
                .iter()
                .filter(|team| {
                    team.template == Some(index)
                        && !team.deleted
                        && (!team
                            .native_instance
                            .is_some_and(|native| game.team_membership.active(native))
                            || team.members.iter().any(|&id| game.entities[id].alive()))
                })
                .count()
                >= usize::try_from(template.max_instances).unwrap_or(usize::MAX)
        {
            continue;
        }
        let Some((script_index, script)) = data
            .scripts
            .iter()
            .enumerate()
            .find(|(_, script)| script.name == template.condition)
        else {
            continue;
        };
        if !scripts::difficulty(script, state)
            || scripts::conditions(game, rules, state, script_index, None) != Some(true)
            || !possible(game, state, template, rules)
        {
            continue;
        }
        if state.priorities[index] > priority {
            choices.clear();
            priority = state.priorities[index];
        }
        if state.priorities[index] == priority {
            choices.push(index);
        }
    }
    if recruitment::reinforce(game, rules, state, priority) {
        state.team_timer = adjusted_timer(
            rules.team_seconds,
            game.players[state.owner].cash,
            rules,
            false,
        );
        collectors::queue(game, rules, state);
        queue_units(game, rules, state);
    } else if let Ok(maximum) = u32::try_from(choices.len().saturating_sub(1))
        && !choices.is_empty()
    {
        let selected = choices[usize::try_from(game.random_between(maximum)).unwrap_or(0)];
        queue(game, rules, state, selected, false);
        state.team_timer = adjusted_timer(
            rules.team_seconds,
            game.players[state.owner].cash,
            rules,
            false,
        );
        // AISkirmishPlayer::processTeamBuilding queues the new recipe immediately.
        collectors::queue(game, rules, state);
        queue_units(game, rules, state);
    }
    state.team_delay = TEAM_RETRY_FRAMES;
}
fn possible(game: &Skirmish, state: &State, template: &AiTeam, rules: &OpponentRules) -> bool {
    let mut cost = 0.0;
    let mut idle = false;
    for entry in &template.units {
        let Some(index) = game.catalog.iter().position(|unit| unit.name == entry.name) else {
            return false;
        };
        if factory(game, state, index, true).is_none() {
            return false;
        }
        idle |= factory(game, state, index, false).is_some();
        let Ok(cost_each) = u16::try_from(game.build_cost(state.owner, index)) else {
            return false;
        };
        let Ok(total) = u16::try_from(entry.maximum.saturating_add(entry.minimum)) else {
            return false;
        };
        // AIPlayer::isPossibleToBuildTeam accumulates into Int after each source float product.
        let unit_cost = f32::from(cost_each) * (f32::from(total) / 2.0);
        cost = (cost + unit_cost).trunc();
    }
    let available = f64::from(game.players[state.owner].cash);
    idle && available >= f64::from((cost * rules.team_resources_to_start).trunc())
}
pub(super) fn factory(
    game: &Skirmish,
    state: &State,
    type_index: usize,
    busy: bool,
) -> Option<usize> {
    let mut last_busy = None;
    for entry in &state.buildings {
        let Some(id) = entry.object else {
            continue;
        };
        let actor = &game.entities[id];
        if !actor.exists()
            || actor.owner != state.owner
            || actor.under_construction()
            || actor.selling()
            || game.catalog[actor.type_index].production.is_none()
            || !game.production_possible(id, type_index)
        {
            continue;
        }
        if actor.queue.is_empty() {
            return Some(id);
        }
        if busy {
            last_busy = Some(id);
        }
    }
    last_busy
}
pub(super) fn queue(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    index: usize,
    priority: bool,
) {
    if state.enabled & 2 == 0 {
        return;
    }
    let template = &rules.factions[state.faction].teams[index];
    let mut orders = Vec::new();
    for required in [false, true] {
        for unit in &template.units {
            let Some(type_index) = game.catalog.iter().position(|kind| kind.name == unit.name)
            else {
                state.report(&format!("Team {}: missing {}", template.name, unit.name));
                return;
            };
            let count = if required {
                unit.minimum
            } else {
                unit.maximum - unit.minimum
            };
            if count > 0 {
                orders.insert(
                    0,
                    WorkOrder {
                        type_index,
                        remaining: count,
                        producer: None,
                        required,
                        resource_gatherer: false,
                    },
                );
            }
        }
    }
    if orders.is_empty() {
        return;
    }
    let existing = template
        .singleton
        .then(|| {
            state
                .teams
                .iter()
                .position(|team| team.template == Some(index) && !team.deleted)
        })
        .flatten();
    if priority
        && existing.is_some_and(|team| {
            state.teams[team]
                .members
                .iter()
                .any(|&id| game.entities[id].alive())
        })
    {
        return;
    }
    let team = existing.unwrap_or_else(|| {
        let team = state.teams.len();
        state.teams.push(Team::new(
            Some(index),
            game.tick,
            rules.factions[state.faction].scripts.len(),
        ));
        let prototype = state.team_prototypes[index];
        state.teams[team].native_instance = Some(if template.singleton {
            game.team_membership
                .named_team(state.owner, &template.name)
                .expect("singleton AI team")
        } else {
            game.team_membership.create_team(prototype)
        });
        team
    });
    // TeamFactory::createInactiveTeam executes once without the calling team;
    // AIPlayer::buildSpecificAITeam then executes again with the queued team.
    lifecycle::production_actions(game, rules, state, team, None);
    state.queue_request(team, orders, game.tick, priority);
    lifecycle::production_actions(game, rules, state, team, Some(team));
}

fn queue_units(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) {
    for request in state.build_queue.clone() {
        for order in 0..state.requests[request].orders.len() {
            recruitment::fill(game, rules, state, request, order);
            let item = &state.requests[request].orders[order];
            if item.remaining == 0 || item.producer.is_some() {
                // WorkOrder::validateFactory runs in queueUnits, after expiry/readiness.
                if item.producer.is_some_and(|id| {
                    !game.entities[id].alive() || game.entities[id].owner != state.owner
                }) {
                    state.requests[request].orders[order].producer = None;
                }
                continue;
            }
            let type_index = item.type_index;
            if let Some(producer) =
                factory(game, state, type_index, state.requests[request].priority)
                && game.queue_unit(producer, type_index).is_ok()
            {
                state.requests[request].orders[order].producer = Some(producer);
            }
        }
    }
}
fn run_teams(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) {
    // Player::update: source prototype order, newest instance first per prototype.
    for native in game.team_membership.player_teams(state.owner) {
        let Some(index) = state
            .teams
            .iter()
            .position(|team| team.native_instance == Some(native))
        else {
            continue;
        };
        let Some(template) = state.teams[index]
            .template
            .filter(|_| !state.teams[index].deleted)
        else {
            continue;
        };
        let template = &rules.factions[state.faction].teams[template];
        for name in &template.generic_scripts {
            if let Some(script) = rules.factions[state.faction]
                .scripts
                .iter()
                .position(|script| script.name == *name)
            {
                run_generic_script(game, rules, state, script, index);
            }
        }
    }
}
pub(super) fn run_script(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    script: usize,
    team: Option<usize>,
) {
    let definition = &rules.factions[state.faction].scripts[script];
    let runtime = &state.scripts[script];
    if !runtime.active || game.tick < runtime.next || !scripts::difficulty(definition, state) {
        return;
    }
    state.scripts[script].next = game.tick + u64::from(definition.delay_frames);
    let Some(result) = scripts::conditions(game, rules, state, script, team) else {
        return;
    };
    let actions = if result {
        &definition.actions
    } else {
        &definition.false_actions
    };
    for action in actions {
        scripts::execute(game, rules, state, action, team);
    }
    if definition.flags & 2 != 0 && (result || !actions.is_empty()) {
        state.scripts[script].active = false;
    }
}

fn run_generic_script(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    script: usize,
    team: usize,
) {
    // Team::updateGenericScripts tests conditions directly. Global script active,
    // difficulty and periodic-delay fields do not gate this per-team hook.
    let definition = &rules.factions[state.faction].scripts[script];
    if !state.teams[team].scripts[script].active
        || scripts::conditions(game, rules, state, script, Some(team)) != Some(true)
    {
        return;
    }
    if definition.flags & 2 != 0 {
        state.teams[team].scripts[script].active = false;
    }
    for action in &definition.actions {
        scripts::execute(game, rules, state, action, Some(team));
    }
}
/// Returns whether the native sequential-script iterator advances this frame.
pub(super) fn sequence(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    team: usize,
) -> bool {
    if state.teams[team].deleted {
        state.teams[team].sequence = None;
        state.teams[team].pending_sequences.clear();
        return false;
    }
    let Some((script, instruction)) = state.teams[team].sequence else {
        return false;
    };
    let members = sequence_group(game, state, team);
    if !sequence_idle(game, &members) {
        return true;
    }
    let Some(call) = rules.factions[state.faction].scripts[script]
        .actions
        .get(instruction)
    else {
        state.teams[team].sequence = state.teams[team]
            .pending_sequences
            .pop_front()
            .map(|script| (script, 0));
        return false;
    };
    if matches!(
        call.name.as_str(),
        "SKIRMISH_WAIT_FOR_COMMANDBUTTON_AVAILABLE_ALL"
            | "SKIRMISH_WAIT_FOR_COMMANDBUTTON_AVAILABLE_PARTIAL"
    ) {
        let Some(ready) = super::commands::button_ready(game, rules, state, call, Some(team))
        else {
            state.report(&call.name);
            return true;
        };
        if !ready {
            return true;
        }
    } else {
        scripts::execute(game, rules, state, call, Some(team));
    }
    state.teams[team].sequence = Some((script, instruction + 1));
    // Actions may dissolve the old AIGroup. Native rebuilds it before testing
    // idle/death, and abandons all chained scripts when the group is dead.
    let members = sequence_group(game, state, team);
    let idle = sequence_idle(game, &members);
    if idle
        && members
            .iter()
            .all(|&id| game.entities[id].is_effectively_dead())
    {
        state.teams[team].sequence = None;
        state.teams[team].pending_sequences.clear();
    }
    !idle
}

fn sequence_group(game: &mut Skirmish, state: &State, team: usize) -> Vec<usize> {
    let members = state.teams[team]
        .native_instance
        .map_or_else(Vec::new, |native| {
            game.team_membership.team_objects(native).to_vec()
        });
    game.materialize_native_group(&members)
}

fn sequence_idle(game: &Skirmish, members: &[usize]) -> bool {
    members.iter().all(|&id| {
        let actor = &game.entities[id];
        actor.ai.registration.is_none() || actor.ai_idle() || actor.is_effectively_dead()
    })
}

fn idle_team_group(game: &mut Skirmish, state: &State, team: usize) {
    let source = crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT;
    for id in sequence_group(game, state, team) {
        if game.entities[id].ai.registration.is_some() {
            game.native_idle_from(id, source);
        } else {
            for passenger in game.passengers(id).to_vec() {
                if game.entities[passenger].ai.registration.is_some() {
                    game.native_idle_from(passenger, source);
                }
            }
        }
        game.group_spawn_idle(id, source);
    }
}

fn append_sequence(game: &mut Skirmish, state: &mut State, team: usize, script: usize) {
    idle_team_group(game, state, team);
    if state.teams[team].sequence.is_some() {
        state.teams[team].pending_sequences.push_back(script);
    } else {
        state.teams[team].sequence = Some((script, 0));
        game.opponent_sequences.push((state.owner, team));
    }
}

pub(super) fn action(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    team: Option<usize>,
) -> Option<()> {
    if call.name == "TEAM_MERGE_INTO_TEAM" {
        return merge(game, rules, state, call, team);
    }
    if super::commands::button_action(game, rules, state, call, team).is_some() {
        return Some(());
    }
    if !team_action_name(&call.name) {
        return None;
    }
    let Some(team) = named_team(game, rules, state, &call.parameters.first()?.text, team) else {
        return Some(());
    };
    if super::transports::action(game, state, call, team).is_some() {
        return Some(());
    }
    match call.name.as_str() {
        "TEAM_STOP" | "TEAM_STOP_AND_DISBAND" => {
            idle_team_group(game, state, team);
            if call.name == "TEAM_STOP_AND_DISBAND" {
                // doTeamStop(TRUE) merges members into the player's default team.
                // The singleton instance survives.
                super::recruitment::disband(game, &mut state.teams[team]);
            }
        }
        "TEAM_INCREASE_PRIORITY" | "TEAM_DECREASE_PRIORITY" => {
            let index = state.teams[team].template?;
            let definition = &rules.factions[state.faction].teams[index];
            state.priorities[index] = if call.name == "TEAM_INCREASE_PRIORITY" {
                state.priorities[index].wrapping_add(definition.priority_success)
            } else {
                state.priorities[index].wrapping_sub(definition.priority_failure)
            };
        }
        "TEAM_EXECUTE_SEQUENTIAL_SCRIPT" => {
            let name = &call.parameters.get(1)?.text;
            let script = rules.factions[state.faction]
                .scripts
                .iter()
                .position(|script| script.name == *name)?;
            append_sequence(game, state, team, script);
        }
        "TEAM_HUNT" => {
            let Some(native) = state.teams[team].native_instance else {
                return Some(());
            };
            let members = game.team_membership.team_objects(native).to_vec();
            for id in game.materialize_native_group(&members) {
                if game.entities[id].ai.registration.is_some() {
                    game.native_hunt_from(id, 1);
                }
            }
        }
        "SKIRMISH_MOVE_TO_APPROACH_PATH" => {
            map::begin(
                game,
                rules,
                state,
                team,
                &call.parameters.get(1)?.text,
                None,
            );
        }
        "SKIRMISH_FOLLOW_APPROACH_PATH" => {
            map::begin(
                game,
                rules,
                state,
                team,
                &call.parameters.get(1)?.text,
                Some(call.parameters.get(2)?.integer != 0),
            );
        }
        _ => return configure_team(game, rules, state, call, team),
    }
    Some(())
}

fn team_action_name(name: &str) -> bool {
    matches!(
        name,
        "TEAM_STOP"
            | "TEAM_STOP_AND_DISBAND"
            | "TEAM_INCREASE_PRIORITY"
            | "TEAM_DECREASE_PRIORITY"
            | "TEAM_EXECUTE_SEQUENTIAL_SCRIPT"
            | "TEAM_HUNT"
            | "SKIRMISH_MOVE_TO_APPROACH_PATH"
            | "SKIRMISH_FOLLOW_APPROACH_PATH"
            | "TEAM_EXIT_ALL"
            | "TEAM_EXIT_ALL_BUILDINGS"
            | "TEAM_LOAD_TRANSPORTS"
            | "TEAM_ENTER_NAMED"
            | "TEAM_MOVE_TOWARDS_NEAREST_OBJECT_TYPE"
            | "TEAM_GARRISON_NEAREST_BUILDING"
            | "TEAM_GUARD_AREA"
            | "TEAM_ATTACK_AREA"
            | "TEAM_GUARD_IN_TUNNEL_NETWORK"
            | "TEAM_CAPTURE_NEAREST_UNOWNED_FACTION_UNIT"
            | "TEAM_GUARD_OBJECT"
            | "TEAM_APPLY_ATTACK_PRIORITY_SET"
            | "TEAM_AVAILABLE_FOR_RECRUITMENT"
            | "TEAM_SET_ATTITUDE"
    )
}

fn configure_team(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    team: usize,
) -> Option<()> {
    match call.name.as_str() {
        "TEAM_CAPTURE_NEAREST_UNOWNED_FACTION_UNIT" => {
            capture_unowned(game, state, team);
        }
        "TEAM_GUARD_IN_TUNNEL_NETWORK" => {
            let Some(native) = state.teams[team].native_instance else {
                return Some(());
            };
            for id in game.team_membership.team_objects(native).to_vec() {
                game.native_guard_tunnel_from(id, crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT);
            }
        }
        "TEAM_ATTACK_AREA" => {
            let Some(area) = map::area(rules, state, &call.parameters.get(1)?.text) else {
                return Some(());
            };
            let Some(native) = state.teams[team].native_instance else {
                return Some(());
            };
            let members = game.team_membership.team_objects(native).to_vec();
            for id in game.materialize_native_group(&members) {
                game.native_attack_area_from(
                    id,
                    area.points.clone(),
                    crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT,
                );
            }
        }
        "TEAM_GUARD_AREA" => {
            let Some(area) = map::area(rules, state, &call.parameters.get(1)?.text) else {
                return Some(());
            };
            let area = rules
                .map
                .areas
                .iter()
                .position(|candidate| candidate.name == area.name)?;
            for &id in &state.teams[team].members {
                let _ = game.guard_area(id, area);
            }
        }
        "TEAM_GUARD_OBJECT" => {
            let Some(target) = game
                .named_map_object(&call.parameters.get(1)?.text)
                .filter(|&target| game.entities[target].exists())
            else {
                return Some(());
            };
            let Some(native) = state.teams[team].native_instance else {
                return Some(());
            };
            let members = game.team_membership.team_objects(native).to_vec();
            for id in game.materialize_native_group(&members) {
                if game.entities[id].ai.registration.is_some() {
                    game.native_guard_object_from(
                        id,
                        target,
                        crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT,
                    );
                }
            }
        }
        "TEAM_APPLY_ATTACK_PRIORITY_SET" => {
            let index = priorities::find(game, &call.parameters.get(1)?.text);
            if let Some(template) = state.teams[team].template
                && index.is_some()
            {
                state.attack_priorities[template] = index;
            }
            for &id in &state.teams[team].members {
                game.entities[id].ai.attack_priority = index;
            }
        }
        "TEAM_AVAILABLE_FOR_RECRUITMENT" => {
            state.teams[team].recruitable = Some(call.parameters.get(1)?.integer != 0);
        }
        "TEAM_SET_ATTITUDE" => {
            let attitude = call.parameters.get(1)?.integer;
            if !(-2..=2).contains(&attitude) {
                return None;
            }
            for &id in &state.teams[team].members {
                game.entities[id].ai.mood.attitude = attitude;
            }
        }
        _ => return garrisons::action(game, rules, state, call, team),
    }
    Some(())
}

fn capture_unowned(game: &mut Skirmish, state: &State, team: usize) {
    let Some(native) = state.teams[team].native_instance else {
        return;
    };
    let members = game.team_membership.team_objects(native).to_vec();
    let members = game.materialize_native_group(&members);
    let Some(center) = game.native_group_center(&members) else {
        return;
    };
    let point = [center[0], center[1]];
    let mut target = None;
    let mut nearest = 1_000_000.0_f32 * 1_000_000.0;
    let mut last_ring = f64::INFINITY;
    for (ring, id) in game.partition.outward_range_rings(point, 1_000_000.0) {
        if ring > last_ring {
            break;
        }
        let actor = &game.entities[id];
        if !actor.exists()
            || !actor.unmanned()
            || actor.is_off_map()
            || game.allied(state.owner, actor.owner)
        {
            continue;
        }
        let distance = crate::skirmish::movement::distance_squared(point, actor.position);
        if distance < nearest {
            nearest = distance;
            target = Some(id);
            last_ring = ring;
        }
    }
    if let Some(target) = target {
        for id in members {
            game.native_enter_from(id, target, crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT);
        }
    }
}

pub(super) fn condition(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<bool> {
    let name = &call.parameters.first()?.text;
    if call.name == "TEAM_HAS_UNITS" {
        return Some(team_has_units(game, rules, state, name, caller));
    }
    let team = named_team(game, rules, state, name, caller);
    match call.name.as_str() {
        "TEAM_DESTROYED" => Some(team.is_some_and(|team| {
            !state.teams[team]
                .members
                .iter()
                .any(|&id| scripts::counts_as_object(game, id))
        })),
        "TEAM_INSIDE_AREA_PARTIALLY"
        | "TEAM_OUTSIDE_AREA_ENTIRELY"
        | "TEAM_ENTERED_AREA_ENTIRELY" => {
            let Some(area) = map::area(rules, state, &call.parameters.get(1)?.text) else {
                return Some(call.name == "TEAM_OUTSIDE_AREA_ENTIRELY");
            };
            let area = rules
                .map
                .areas
                .iter()
                .position(|candidate| std::ptr::eq(candidate, area))?;
            let filter = call.parameters.get(2)?.integer;
            let considered = |id: usize| {
                let actor = &game.entities[id];
                let surfaces = if actor.ai.registration.is_some() {
                    actor.locomotor_surfaces(&game.catalog[actor.type_index])
                } else {
                    1
                };
                let mask = (filter & 1) | ((filter & 2) << 2);
                actor.alive() && !game.attack_kind(id, "INERT") && i32::from(surfaces) & mask != 0
            };
            if call.name == "TEAM_ENTERED_AREA_ENTIRELY" {
                return Some(team.is_some_and(|team| {
                    let Some(native) = state.teams[team].native_instance else {
                        return false;
                    };
                    if !game.trigger_state.entered_teams.contains(&native) {
                        return false;
                    }
                    let mut entered = false;
                    let mut outside = false;
                    for &id in game.team_membership.team_objects(native) {
                        if !considered(id) {
                            continue;
                        }
                        if game.trigger_state.entered(id, area, game.tick) {
                            entered = true;
                        } else if !game.trigger_state.inside(id, area) {
                            outside = true;
                        }
                    }
                    entered && !outside
                }));
            }
            let inside = team.is_some_and(|team| {
                state.teams[team]
                    .members
                    .iter()
                    .any(|&id| considered(id) && game.trigger_state.inside(id, area))
            });
            Some(inside == (call.name == "TEAM_INSIDE_AREA_PARTIALLY"))
        }
        "TEAM_SOME_HAVE_OBJECT_STATUS" if call.parameters.get(1)?.text == "IS_FIRING_WEAPON" => {
            Some(team.is_some_and(|team| {
                state.teams[team]
                    .members
                    .iter()
                    .any(|&id| game.entities[id].is_firing_weapon())
            }))
        }
        _ => None,
    }
}

fn team_has_units(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &State,
    name: &str,
    caller: Option<usize>,
) -> bool {
    let has_units = |team: &Team| {
        team.members.iter().any(|&id| {
            game.entities[id].alive()
                && !["STRUCTURE", "PROJECTILE", "MINE"]
                    .iter()
                    .any(|kind| game.attack_kind(id, kind))
        })
    };
    if name == "<This Team>" {
        return caller.is_some_and(|team| has_units(&state.teams[team]));
    }
    let Some(template) = rules.factions[state.faction]
        .teams
        .iter()
        .position(|team| team.name == name)
    else {
        return false;
    };
    if let Some(caller) = caller.filter(|&team| state.teams[team].template == Some(template)) {
        return has_units(&state.teams[caller]);
    }
    state
        .teams
        .iter()
        .any(|team| !team.deleted && team.template == Some(template) && has_units(team))
}

fn merge(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    caller: Option<usize>,
) -> Option<()> {
    let Some(source) = named_team(game, rules, state, &call.parameters.first()?.text, caller)
    else {
        return Some(());
    };
    let name = &call.parameters.get(1)?.text;
    let destination = named_team(game, rules, state, name, caller).or_else(|| {
        let template = rules.factions[state.faction]
            .teams
            .iter()
            .position(|team| team.name == *name)?;
        let native = game.team_membership.find_team(state.owner, name)?;
        if let Some(existing) = state
            .teams
            .iter()
            .position(|team| team.native_instance == Some(native) && !team.deleted)
        {
            return Some(existing);
        }
        let index = state.teams.len();
        let mut team = Team::new(
            Some(template),
            game.tick,
            rules.factions[state.faction].scripts.len(),
        );
        team.native_instance = Some(native);
        state.teams.push(team);
        lifecycle::production_actions(game, rules, state, index, None);
        Some(index)
    });
    let Some(destination) = destination else {
        return Some(());
    };
    if source == destination {
        return None;
    }
    let members = state.teams[source].native_instance.map_or_else(
        || state.teams[source].members.clone(),
        |native| game.team_membership.team_objects(native).to_vec(),
    );
    for id in members {
        recruitment::transfer(game, rules, state, id, destination);
    }
    // deleteTeam deletes remaining members; an emptied singleton remains available.
    if let Some(native) = state.teams[destination].native_instance {
        game.team_membership.activate(native);
    }
    Some(())
}

pub(super) fn named_team(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &State,
    name: &str,
    caller: Option<usize>,
) -> Option<usize> {
    // ScriptEngine::getTeamNamed: calling instance precedes prototype lookup.
    if name == "<This Team>" {
        return caller;
    }
    let template = rules.factions[state.faction]
        .teams
        .iter()
        .position(|team| team.name == name)?;
    if caller.is_some_and(|id| state.teams[id].template == Some(template)) {
        return caller;
    }
    state.teams.iter().rposition(|team| {
        team.template == Some(template)
            && !team.deleted
            && (!rules.factions[state.faction].teams[template].singleton
                || team
                    .native_instance
                    .is_some_and(|native| game.team_membership.active(native)))
    })
}
