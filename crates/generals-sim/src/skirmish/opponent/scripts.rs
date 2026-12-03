use super::{
    AiCall, AiScript, Counter, OpponentRules, State, construction, defenses, map, priorities,
    recruitment, teams,
};
use crate::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use crate::skirmish::Skirmish;
use crate::skirmish::object_state::OBJECT_STATUS_UNDER_CONSTRUCTION;

pub(super) fn update(game: &mut Skirmish, rules: &OpponentRules, state: &mut State) {
    // ScriptEngine::update decrements timers before evaluating this frame's scripts.
    for counter in state.counters.values_mut() {
        if counter.countdown && counter.value >= 0 {
            counter.value -= 1;
        }
    }
    let data = &rules.factions[state.faction];
    for (index, script) in data.scripts.iter().enumerate() {
        if script.flags & 32 != 0
            || script
                .group
                .is_some_and(|group| !state.groups[group] || data.groups[group].subroutine)
            || !state.scripts[index].active
            || !difficulty(script, state)
            || game.tick < state.scripts[index].next
        {
            continue;
        }
        if script.delay_frames > 0 {
            state.scripts[index].next = game.tick + u64::from(script.delay_frames);
        }
        let Some(result) = conditions(game, rules, state, index, None) else {
            continue;
        };
        let actions = if result {
            &script.actions
        } else {
            &script.false_actions
        };
        for call in actions {
            execute(game, rules, state, call, None);
        }
        // ScriptEngine::executeScript also deactivates a one-shot with ELSE actions.
        if script.flags & 2 != 0 && (result || !actions.is_empty()) {
            state.scripts[index].active = false;
        }
    }
}

pub(super) const fn difficulty(script: &AiScript, state: &State) -> bool {
    script.flags & (4 << state.difficulty_index()) != 0
}

pub(super) fn conditions(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    script_index: usize,
    team: Option<usize>,
) -> Option<bool> {
    let script = &rules.factions[state.faction].scripts[script_index];
    let mut unknown = false;
    for (branch_index, branch) in script.conditions.iter().enumerate() {
        if branch.is_empty() {
            continue;
        }
        let mut accepted = true;
        for (call_index, call) in branch.iter().enumerate() {
            let key = (script_index, branch_index, call_index);
            let result = if matches!(
                call.name.as_str(),
                "BUILT_BY_PLAYER" | "PLAYER_HAS_OBJECT_COMPARISON"
            ) {
                cached_object_count(game, state, call, key)
            } else if call.name == "SKIRMISH_TECH_BUILDING_WITHIN_DISTANCE" {
                tech_within_distance(game, rules, state, call, key)
            } else if call.name == "SKIRMISH_SPECIAL_POWER_READY" {
                super::powers::ready(game, state, call, key)
            } else if matches!(
                call.name.as_str(),
                "SUPPLY_SOURCE_SAFE"
                    | "SKIRMISH_VALUE_IN_AREA"
                    | "PLAYER_HAS_COMPARISON_UNIT_TYPE_IN_TRIGGER_AREA"
            ) {
                cached_condition(game, rules, state, call, key)
            } else {
                condition(game, rules, state, call, team)
            };
            match result {
                Some(true) => {}
                Some(false) => {
                    accepted = false;
                    break;
                }
                None => {
                    state.report(&call.name);
                    unknown = true;
                    accepted = false;
                    break;
                }
            }
        }
        if accepted {
            return Some(true);
        }
    }
    if unknown { None } else { Some(false) }
}
fn condition(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
    team: Option<usize>,
) -> Option<bool> {
    let p = &call.parameters;
    Some(match call.name.as_str() {
        "CONDITION_TRUE" => true,
        "CONDITION_FALSE" => false,
        "COUNTER" => compare(
            i64::from(state.counters.get(&p.first()?.text).map_or(0, |c| c.value)),
            p.get(1)?.integer,
            i64::from(p.get(2)?.integer),
        ),
        "FLAG" => *state.flags.get(&p.first()?.text).unwrap_or(&false) == (p.get(1)?.integer != 0),
        "TIMER_EXPIRED" => state
            .counters
            .get(&p.first()?.text)
            .is_some_and(|counter| counter.countdown && counter.value < 1),
        // ScriptConditions::evaluatePlayerHasCredits compares the authored
        // threshold on the left, unlike the object-count comparison above.
        "PLAYER_HAS_CREDITS" => compare(
            i64::from(p.first()?.integer),
            p.get(1)?.integer,
            i64::from(game.players[owner(state, &p.get(2)?.text)?].cash),
        ),
        "UNIT_HEALTH" => {
            if let Some(id) = game.named_map_object(&p.first()?.text) {
                let actor = &game.entities[id];
                let health = actor.health * 100.0;
                let initial = actor.damage_state.initial_health;
                let percent = ((health + initial / 2.0) / initial).trunc();
                let value = p.get(2)?.integer;
                compare_real(percent, p.get(1)?.integer, signed_real(value))
            } else {
                false
            }
        }
        "PLAYER_ALL_DESTROYED" => owner(state, &p.first()?.text).is_none_or(|owner| {
            !game
                .team_membership
                .player_objects(owner)
                .into_iter()
                .any(|id| counts_as_object(game, id))
        }),
        "NAMED_NOT_DESTROYED" => game
            .named_map_object(&p.first()?.text)
            .is_some_and(|id| game.entities[id].alive()),
        "START_POSITION_IS" => owner(state, &p.first()?.text).is_some_and(|owner| {
            game.start_positions[owner]
                == p.get(1)
                    .and_then(|value| usize::try_from(value.integer - 1).ok())
        }),
        "SKIRMISH_PLAYER_FACTION" => {
            // ScriptConditions::evaluateSkirmishPlayerIsFaction compares the
            // player's actual PlayerTemplate Side, not its base-family enum.
            let player = &p.first()?.text;
            let side = p.get(1)?.text.as_str();
            owner(state, player)
                .is_some_and(|owner| game.players[owner].side.as_deref().unwrap_or("") == side)
        }
        "SKIRMISH_UNOWNED_FACTION_UNIT_EXISTS" => {
            let count = game
                .team_membership
                .player_objects(game.neutral_owner())
                .into_iter()
                .filter(|&id| game.entities[id].exists() && game.entities[id].unmanned())
                .count();
            compare(
                i64::try_from(count).ok()?,
                p.get(1)?.integer,
                i64::from(p.get(2)?.integer),
            )
        }
        _ => {
            return player_state_condition(game, state, call)
                .or_else(|| teams::condition(game, rules, state, call, team));
        }
    })
}
fn player_state_condition(game: &mut Skirmish, state: &State, call: &AiCall) -> Option<bool> {
    let p = &call.parameters;
    Some(match call.name.as_str() {
        "PLAYER_HAS_POWER" | "PLAYER_HAS_NO_POWER" => {
            let player = &game.players[owner(state, &p.first()?.text)?];
            let sufficient = game.tick >= player.energy.sabotaged_until
                && player.energy.production >= player.energy.consumption;
            sufficient == (call.name == "PLAYER_HAS_POWER")
        }
        "PLAYER_POWER_COMPARE_PERCENT" => {
            let player = &game.players[owner(state, &p.first()?.text)?];
            let ratio = if game.tick < player.energy.sabotaged_until {
                0.0
            } else if player.energy.consumption == 0.0 {
                player.energy.production
            } else {
                player.energy.production / player.energy.consumption
            };
            let percent = signed_real(p.get(2)?.integer) / 100.0;
            compare_real(ratio, p.get(1)?.integer, percent)
        }
        "PLAYER_ACQUIRED_SCIENCE" => {
            let player = owner(state, &p.first()?.text)?;
            let science = &p.get(1)?.text;
            let pending = &mut game.players[player].acquired_sciences;
            pending
                .iter()
                .position(|name| name == science)
                .is_some_and(|index| {
                    pending.remove(index);
                    true
                })
        }
        "PLAYER_BUILT_UPGRADE" => {
            let player = owner(state, &p.first()?.text)?;
            let name = &p.get(1)?.text;
            let pending = &mut game.players[player].completed_upgrades;
            pending
                .iter()
                .position(|upgrade| upgrade == name)
                .is_some_and(|index| {
                    pending.remove(index);
                    true
                })
        }
        "PLAYER_TRIGGERED_SPECIAL_POWER" | "PLAYER_COMPLETED_SPECIAL_POWER" => {
            let owner = owner(state, &p.first()?.text)?;
            let name = &p.get(1)?.text;
            let events = if call.name == "PLAYER_TRIGGERED_SPECIAL_POWER" {
                &mut game.special_power_triggers
            } else {
                &mut game.completed_special_powers
            };
            events
                .iter()
                .position(|event| event.owner == owner && event.power == *name)
                .is_some_and(|index| {
                    events.remove(index);
                    true
                })
        }
        _ => return None,
    })
}

fn cached_condition(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    key: (usize, usize, usize),
) -> Option<bool> {
    let supply = call.name == "SUPPLY_SOURCE_SAFE";
    let p = &call.parameters;
    let player_name = &p.first()?.text;
    let value = call.name == "SKIRMISH_VALUE_IN_AREA";
    let unit_area = call.name == "PLAYER_HAS_COMPARISON_UNIT_TYPE_IN_TRIGGER_AREA";
    if value || unit_area {
        p.get(if value { 3 } else { 4 })?;
        if !matches!(
            player_name.as_str(),
            "<This Player>" | "<This Player's Enemy>"
        ) {
            return None;
        }
    }
    // Native unit-area conditions resolve the trigger before the Player/cache;
    // value-area conditions resolve the Player, then the trigger, then cache.
    if unit_area && map::area(rules, state, &p[4].text).is_none() {
        return Some(false);
    }
    let player = match owner(state, player_name) {
        Some(player) => player,
        None if (value || unit_area) && player_name == "<This Player's Enemy>" => {
            return Some(false);
        }
        None => return None,
    };
    if value && map::area(rules, state, &p[3].text).is_none() {
        return Some(false);
    }
    if let Some(&(frame, result)) = state.cached_conditions.get(&key) {
        let changed = game
            .trigger_state
            .entered_teams
            .iter()
            .any(|&team| game.team_membership.team_owner(team) == player);
        let count_frame = game.trigger_state.object_count_changed_at;
        let count_changed = if call.name == "SKIRMISH_VALUE_IN_AREA" {
            count_frame != frame
        } else {
            count_frame > frame
        };
        if if supply {
            game.tick <= frame
        } else {
            !changed && !count_changed
        } {
            return Some(result);
        }
    }
    let result = if supply {
        owner(state, &p.first()?.text).is_some_and(|owner| owner == state.owner)
            && construction::supply_safe(game, rules, state, p.get(1)?.integer)
    } else {
        let owner = owner(state, &p.first()?.text)?;
        let value = call.name == "SKIRMISH_VALUE_IN_AREA";
        let area = map::area(rules, state, &p.get(if value { 3 } else { 4 })?.text)?;
        let area = rules
            .map
            .areas
            .iter()
            .position(|candidate| std::ptr::eq(candidate, area))?;
        let mut count = 0_i64;
        for id in game.team_membership.player_objects(owner) {
            let actor = &game.entities[id];
            if !actor.exists() || !game.trigger_state.inside(id, area) {
                continue;
            }
            if value {
                if actor.alive() && !game.attack_kind(id, "INERT") {
                    count += i64::from(game.catalog[actor.type_index].cost);
                }
            } else if (actor.alive() && !game.attack_kind(id, "INERT")
                || game.attack_kind(id, "CRATE"))
                && type_matches(game, state, actor.type_index, &p.get(3)?.text)
            {
                count += 1;
            }
        }
        compare(count, p.get(1)?.integer, i64::from(p.get(2)?.integer))
    };
    state.cached_conditions.insert(
        key,
        (
            if supply {
                game.tick + 60
            } else {
                game.trigger_state.object_count_changed_at
            },
            result,
        ),
    );
    Some(result)
}

fn type_matches(game: &Skirmish, state: &State, kind: usize, name: &str) -> bool {
    game.catalog.iter().any(|template| {
        state.object_lists.get(name).map_or_else(
            || template.name == name,
            |list| list.contains(&template.name),
        ) && game.catalog[kind].equivalent_to(template)
    })
}

// ScriptConditions caches this result on the condition itself, even after capture.
fn tech_within_distance(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    key: (usize, usize, usize),
) -> Option<bool> {
    let Some(owner) = owner(state, &call.parameters.first()?.text) else {
        return Some(false);
    };
    if let Some(&cached) = state.tech_conditions.get(&key) {
        return Some(cached);
    }
    let Some(area) = map::area(rules, state, &call.parameters.get(2)?.text) else {
        return Some(false);
    };
    let (center, radius) = map::bounds(area);
    let radius = radius + call.parameters.get(1)?.real;
    let found = game
        .partition
        .outward_range_rings(center, radius)
        .into_iter()
        .any(|(_, id)| {
            let actor = &game.entities[id];
            let allied = game
                .map_side_relationship(owner, actor.owner)
                .map_or_else(|| game.allied(owner, actor.owner), |relation| relation == 2);
            game.attack_kind(id, "TECH_BUILDING")
                && actor.owner != owner
                && !allied
                && !actor.is_off_map()
                && crate::skirmish::movement::distance_squared(center, actor.position)
                    < radius * radius
        });
    state.tech_conditions.insert(key, found);
    Some(found)
}

fn cached_object_count(
    game: &Skirmish,
    state: &mut State,
    call: &AiCall,
    key: (usize, usize, usize),
) -> Option<bool> {
    let built = call.name == "BUILT_BY_PLAYER";
    let p = &call.parameters;
    p.get(if built { 1 } else { 3 })?;
    let player = &p[usize::from(built)].text;
    // Preserve malformed/unsupported call admission before consulting script data.
    if !matches!(player.as_str(), "<This Player>" | "<This Player's Enemy>") {
        return None;
    }
    let frame = game.trigger_state.object_count_changed_at;
    // Native Condition customData is consulted before resolving the runtime Player.
    if let Some(&(cached_frame, result)) = state.cached_conditions.get(&key)
        && cached_frame == frame
    {
        return Some(result);
    }
    let Some(player) = owner(state, player) else {
        return Some(false);
    };
    let name = &p[if built { 0 } else { 3 }].text;
    if built && !game.catalog.iter().any(|unit| unit.name == *name) {
        return Some(false);
    }
    // BuiltByPlayer returns before writing customData when the authored list
    // resolves no templates; the comparison condition still compares zero.
    let value = match count(game, state, player, name) {
        Some(value) => value,
        None if built => return Some(false),
        None => 0,
    };
    let result = if built {
        value > 0
    } else {
        compare(value, p[1].integer, i64::from(p[2].integer))
    };
    state.cached_conditions.insert(key, (frame, result));
    Some(result)
}

fn count(game: &Skirmish, state: &State, owner: usize, name: &str) -> Option<i64> {
    let templates: Vec<_> = game
        .catalog
        .iter()
        .filter(|unit| {
            state
                .object_lists
                .get(name)
                .map_or_else(|| unit.name == name, |list| list.contains(&unit.name))
        })
        .collect();
    if templates.is_empty() {
        return None;
    }
    Some(
        i64::try_from(
            game.team_membership
                .player_objects(owner)
                .into_iter()
                .filter(|&id| {
                    let entity = &game.entities[id];
                    game.object_status_bits(id) & OBJECT_STATUS_UNDER_CONSTRUCTION == 0
                        && templates
                            .iter()
                            .any(|template| game.catalog[entity.type_index].equivalent_to(template))
                })
                .count(),
        )
        .unwrap_or(i64::MAX),
    )
}
const fn compare(value: i64, op: i32, other: i64) -> bool {
    match op {
        0 => value < other,
        1 => value <= other,
        2 => value == other,
        3 => value >= other,
        4 => value > other,
        5 => value != other,
        _ => false,
    }
}
pub(super) fn owner(state: &State, name: &str) -> Option<usize> {
    match name {
        "<This Player>" => Some(state.owner),
        "<This Player's Enemy>" => state.enemy,
        _ => None,
    }
}

pub(super) fn execute(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    team: Option<usize>,
) {
    if action(game, rules, state, call, team).is_none() {
        state.report(&call.name);
    }
}
fn action(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    team: Option<usize>,
) -> Option<()> {
    let p = &call.parameters;
    match call.name.as_str() {
        "NO_OP" => {}
        "CALL_SUBROUTINE" => {
            super::lifecycle::subroutine(game, rules, state, &p.first()?.text, team);
        }
        "PLAYER_SELL_EVERYTHING" => {
            if let Some(owner) = owner(state, &p.first()?.text) {
                sell_everything(game, owner);
            }
        }
        "SET_COUNTER" => {
            counter(state, &p.first()?.text).value = p.get(1)?.integer;
        }
        "INCREMENT_COUNTER" => {
            let counter = counter(state, &p.get(1)?.text);
            counter.value = counter.value.wrapping_add(p.first()?.integer);
        }
        "DECREMENT_COUNTER" => {
            let counter = counter(state, &p.get(1)?.text);
            counter.value = counter.value.wrapping_sub(p.first()?.integer);
        }
        "SET_FLAG" => {
            state
                .flags
                .insert(p.first()?.text.clone(), p.get(1)?.integer != 0);
        }
        "SET_TIMER" | "SET_MILLISECOND_TIMER" | "SET_RANDOM_TIMER" | "SET_RANDOM_MSEC_TIMER" => {
            let value = timer_value(game, call)?;
            let counter = counter(state, &p.first()?.text);
            counter.value = value;
            counter.countdown = true;
        }
        "ENABLE_SCRIPT" | "DISABLE_SCRIPT" => {
            let name = &p.first()?.text;
            if let Some(id) = rules.factions[state.faction]
                .groups
                .iter()
                .position(|group| group.name == *name)
            {
                state.groups[id] = call.name == "ENABLE_SCRIPT";
            }
            if let Some(id) = rules.factions[state.faction]
                .scripts
                .iter()
                .position(|script| script.name == *name)
            {
                state.scripts[id].active = call.name == "ENABLE_SCRIPT";
            }
        }
        "PLAYER_HUNT" => {
            let player = owner(state, &p.first()?.text)?;
            game.set_player_units_should_hunt(player, true, 1);
        }
        "PLAYER_ENABLE_UNIT_CONSTRUCTION" => {
            if owner(state, &p.first()?.text)? == state.owner {
                state.enabled |= 2;
            }
        }
        "PLAYER_ENABLE_BASE_CONSTRUCTION" => {
            if owner(state, &p.first()?.text)? == state.owner {
                state.enabled |= 1;
            }
        }
        "PLAYER_GIVE_MONEY" => {
            let owner = owner(state, &p.first()?.text)?;
            game.players[owner].cash = game.players[owner]
                .cash
                .saturating_add(u32::try_from(p.get(1)?.integer).ok()?);
        }
        "OBJECTLIST_ADDOBJECTTYPE" => {
            let list = state
                .object_lists
                .entry(p.first()?.text.clone())
                .or_default();
            let name = &p.get(1)?.text;
            if !list.contains(name) {
                list.push(name.clone());
            }
        }
        _ => return production_action(game, rules, state, call, team),
    }
    Some(())
}

fn sell_everything(game: &mut Skirmish, owner: usize) {
    for id in game.team_membership.player_objects(owner) {
        if game.catalog[game.entities[id].type_index]
            .kind_of
            .iter()
            .any(|kind| {
                matches!(
                    kind.as_str(),
                    "COMMANDCENTER"
                        | "FS_POWER"
                        | "FS_FACTORY"
                        | "FS_BASE_DEFENSE"
                        | "FS_TECHNOLOGY"
                        | "FS_SUPPLY_DROPZONE"
                        | "FS_SUPERWEAPON"
                        | "FS_BLACK_MARKET"
                        | "FS_SUPPLY_CENTER"
                        | "FS_STRATEGY_CENTER"
                        | "FS_FAKE"
                        | "FS_INTERNET_CENTER"
                        | "FS_ADVANCED_TECH"
                        | "FS_BARRACKS"
                        | "FS_WARFACTORY"
                        | "FS_AIRFIELD"
                )
            })
        {
            game.sell_structure(id);
        }
    }
}

fn production_action(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    team: Option<usize>,
) -> Option<()> {
    let p = &call.parameters;
    match call.name.as_str() {
        "SKIRMISH_FIRE_SPECIAL_POWER_AT_MOST_COST" => {
            super::powers::fire(game, rules, state, call)?;
        }
        "SKIRMISH_BUILD_BUILDING" => construction::request(state, &p.first()?.text),
        "SKIRMISH_BUILD_BASE_DEFENSE_FRONT" | "SKIRMISH_BUILD_BASE_DEFENSE_FLANK" => {
            let name = &rules.factions[state.faction].defense_template;
            if !defenses::request(game, rules, state, name, call.name.ends_with("FLANK")) {
                return None;
            }
        }
        "SKIRMISH_BUILD_STRUCTURE_FRONT" | "SKIRMISH_BUILD_STRUCTURE_FLANK" => {
            if !defenses::request(
                game,
                rules,
                state,
                &p.first()?.text,
                call.name.ends_with("FLANK"),
            ) {
                return None;
            }
        }
        "SET_ATTACK_PRIORITY_THING" | "SET_DEFAULT_ATTACK_PRIORITY" => {
            priorities::action(game, state, call)?;
        }
        "AI_PLAYER_BUILD_UPGRADE" => {
            if owner(state, &p.first()?.text)? == state.owner {
                let name = &p.get(1)?.text;
                let supported = game.catalog.iter().any(|unit| {
                    unit.maintenance
                        .research
                        .iter()
                        .any(|research| research.name == *name)
                });
                if !supported {
                    return None;
                }
                for building in &state.buildings {
                    let Some(id) = building.object.filter(|&id| game.entities[id].complete())
                    else {
                        continue;
                    };
                    let Some(index) = game.catalog[game.entities[id].type_index]
                        .maintenance
                        .research
                        .iter()
                        .position(|upgrade| upgrade.name == *name && upgrade.player)
                    else {
                        continue;
                    };
                    if game.queue_native_upgrade(id, index) {
                        break;
                    }
                }
            }
        }
        "AI_PLAYER_BUILD_SUPPLY_CENTER" => {
            if owner(state, &p.first()?.text)? == state.owner {
                construction::supply(game, state, &p.get(1)?.text, p.get(2)?.integer);
            }
        }
        "AI_PLAYER_BUILD_TYPE_NEAREST_TEAM" => {
            build_nearest_team(game, rules, state, call, team)?;
        }
        "BUILD_TEAM" => {
            // Player::init qualifies every SCB TEAM parameter with the caller's
            // multiplayer start index (Scripts.cpp Parameter::qualify). Keeping
            // this lookup in its owner profile is the equivalent raw-name model;
            // another slot's same/foreign basename is not the qualified target.
            let name = &p.first()?.text;
            if let Some(index) = rules.factions[state.faction]
                .teams
                .iter()
                .position(|template| template.name == *name)
            {
                teams::queue(game, rules, state, index, true);
            }
            // doBuildTeam guards an absent qualified prototype. A malformed
            // signature still fails above instead of becoming a successful no-op.
        }
        "RECRUIT_TEAM" => {
            let name = &p.first()?.text;
            let index = rules.factions[state.faction]
                .teams
                .iter()
                .position(|template| template.name == *name)?;
            let radius = p.get(1)?.real;
            if !radius.is_finite() {
                return None;
            }
            recruitment::recruit(game, rules, state, index, radius);
        }
        _ => return teams::action(game, rules, state, call, team),
    }
    Some(())
}

fn timer_value(game: &mut Skirmish, call: &AiCall) -> Option<i32> {
    let parameters = &call.parameters;
    let low = parameters.get(1)?;
    if matches!(
        call.name.as_str(),
        "SET_MILLISECOND_TIMER" | "SET_RANDOM_MSEC_TIMER"
    ) {
        let seconds = if call.name == "SET_RANDOM_MSEC_TIMER" {
            let high = parameters.get(2)?.real;
            if !low.real.is_finite() || !high.is_finite() {
                return None;
            }
            crate::skirmish::startup::random_real(&mut game.random, low.real, high)
        } else {
            low.real
        };
        // ScriptEngine::setTimer: ceil(ConvertDurationFromMsecsToFrames(value*1000)).
        let milliseconds = seconds * 1000.0;
        let frames = (milliseconds * (LOGIC_FRAMES_PER_SECOND_REAL / 1000.0)).ceil();
        if !frames.is_finite() {
            return None;
        }
        format!("{frames:.0}").parse().ok()
    } else if call.name == "SET_RANDOM_TIMER" {
        let high = parameters.get(2)?.integer;
        if low.integer >= high {
            return Some(high);
        }
        let width = u32::try_from(i64::from(high) - i64::from(low.integer)).ok()?;
        i32::try_from(i64::from(low.integer) + i64::from(game.random_between(width))).ok()
    } else {
        Some(low.integer)
    }
}

fn build_nearest_team(
    game: &Skirmish,
    rules: &OpponentRules,
    state: &mut State,
    call: &AiCall,
    team: Option<usize>,
) -> Option<()> {
    let p = &call.parameters;
    if owner(state, &p.first()?.text) == Some(state.owner) {
        let name = &p.get(1)?.text;
        let team = teams::named_team(game, rules, state, &p.get(2)?.text, team);
        if let Some((kind, object)) = game.catalog.iter().position(|unit| unit.name == *name).zip(
            team.and_then(|team| state.teams[team].native_instance)
                .and_then(|native| game.team_membership.team_objects(native).first().copied()),
        ) && let Some(position) =
            super::powers::closest_construction_zone(game, kind, game.object_position(object))
        {
            state.buildings.insert(
                0,
                super::Building {
                    name: name.clone(),
                    position: [position[0], position[1]],
                    angle: game.catalog[kind].placement_angle,
                    remaining: 1,
                    automatic: false,
                    priority: true,
                    object: None,
                    destroyed_at: None,
                    supply: None,
                },
            );
            state.build_delay = 0;
        }
    }
    Some(())
}

fn counter<'a>(state: &'a mut State, name: &str) -> &'a mut Counter {
    state.counters.entry(name.to_owned()).or_insert(Counter {
        value: 0,
        countdown: false,
    })
}

pub(super) fn counts_as_object(game: &Skirmish, id: usize) -> bool {
    game.entities[id].alive()
        && !["INERT", "PROJECTILE", "MINE"]
            .iter()
            .any(|kind| game.attack_kind(id, kind))
}

fn compare_real(value: f32, op: i32, other: f32) -> bool {
    use std::cmp::Ordering;
    matches!(
        (op, value.partial_cmp(&other)),
        (0, Some(Ordering::Less))
            | (1, Some(Ordering::Less | Ordering::Equal))
            | (2, Some(Ordering::Equal))
            | (3, Some(Ordering::Greater | Ordering::Equal))
            | (4, Some(Ordering::Greater))
            | (5, Some(Ordering::Less | Ordering::Greater))
    )
}

pub(super) fn signed_real(value: i32) -> f32 {
    let magnitude = crate::skirmish::progression::integer_real(value.unsigned_abs());
    if value < 0 { -magnitude } else { magnitude }
}

#[cfg(test)]
mod credit_tests {
    use super::*;
    use crate::skirmish::{AiParameter, OpponentDifficulty};

    #[test]
    fn credits_compare_original_threshold_against_player_money_for_all_six_operators() {
        let mut game = crate::skirmish::tests::game();
        let rules = super::super::tests::rules(Vec::new());
        let state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
        game.players[1].cash = 50_000;
        for (threshold, expected) in [
            (49_999, [true, true, false, false, false, true]),
            (50_000, [false, true, true, true, false, false]),
            (50_001, [false, false, false, true, true, true]),
        ] {
            for (operator, accepted) in expected.into_iter().enumerate() {
                let parameter = |text: &str, integer| AiParameter {
                    text: text.into(),
                    integer,
                    real: 0.0,
                    position: None,
                };
                let call = AiCall {
                    name: "PLAYER_HAS_CREDITS".into(),
                    parameters: vec![
                        parameter("", threshold),
                        parameter("", i32::try_from(operator).unwrap()),
                        parameter("<This Player>", 0),
                    ],
                };
                assert_eq!(
                    condition(&mut game, &rules, &state, &call, None),
                    Some(accepted),
                    "threshold {threshold}, operator {operator}, cash 50000"
                );
            }
        }
    }
}

// Team::hasAnyObjects excludes damageable inert fields, projectiles and mines.
