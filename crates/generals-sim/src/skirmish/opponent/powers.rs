//! SH `ScriptConditions::evaluateSkirmishSpecialPowerIsReady`, `AIPlayer` targeting.
// AIPlayer special-power targeting and target-value scan minimum radii.
const MIN_POWER_TARGET_RADIUS: f32 = 50.0;
const MIN_TARGET_VALUE_RADIUS: f32 = 40.0;

// AISkirmishPlayer superweapon update's default scan delay.
const POWER_SCAN_DELAY_FRAMES: u64 = 300;
use super::{AiCall, OpponentRules, State};
use crate::skirmish::{Skirmish, movement::distance_squared};
use num_traits::ToPrimitive;

pub(super) fn ready(
    game: &mut Skirmish,
    state: &mut State,
    call: &AiCall,
    key: (usize, usize, usize),
) -> Option<bool> {
    let name = &call.parameters.get(1)?.text;
    if state
        .power_conditions
        .get(&key)
        .is_some_and(|&next| game.tick < next)
    {
        return Some(false);
    }
    let Some(owner) = super::scripts::owner(state, &call.parameters.first()?.text) else {
        return Some(false);
    };
    let mut next = game.tick + POWER_SCAN_DELAY_FRAMES;
    for id in game.team_membership.player_objects(owner) {
        let actor = &game.entities[id];
        if !actor.exists() || actor.under_construction() || game.object_disabled(id) {
            continue;
        }
        let Some(power) = game.catalog[actor.type_index]
            .special_powers
            .iter()
            .find(|power| power.name == *name)
        else {
            continue;
        };
        if !power.required_science.is_empty()
            && !power.required_science.eq_ignore_ascii_case("NONE")
            && !game.players[owner].has_science(&power.required_science)
        {
            continue;
        }
        if game.special_power_ready(id, name) {
            return Some(true);
        }
        if let Some(frame) = game.special_power_ready_frame(id, name) {
            next = next.min(u64::from(frame));
        }
    }
    state.power_conditions.insert(key, next);
    Some(false)
}

pub(super) fn fire(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    call: &AiCall,
) -> Option<()> {
    let name = &call.parameters.get(1)?.text;
    let Some(owner) = super::scripts::owner(state, &call.parameters.first()?.text) else {
        return Some(());
    };
    let Some(enemy) = state.enemy else {
        return Some(());
    };
    let mut fired_team = None;
    for id in game.team_membership.player_objects(owner) {
        let team = game.team_membership.team_of(id);
        if team == fired_team || !game.entities[id].exists() {
            continue;
        }
        let Some(power) = game.catalog[game.entities[id].type_index]
            .special_powers
            .iter()
            .find(|power| power.name == *name)
        else {
            continue;
        };
        let radius = power.radius_cursor_radius.max(MIN_POWER_TARGET_RADIUS);
        let power_type = power.power_type.clone();
        if !game.special_power_ready(id, name) {
            continue;
        }
        let mut target = target(game, rules, state, enemy, &power_type, radius);
        if power_type == "SPECIAL_SNEAK_ATTACK" {
            let reference = game.catalog[game.entities[id].type_index]
                .behavior
                .ocl_powers
                .iter()
                .find(|power| power.power == *name)
                .map(|power| power.reference.as_str());
            if let Some(kind) =
                reference.and_then(|name| game.catalog.iter().position(|unit| unit.name == name))
            {
                target =
                    target.and_then(|position| closest_construction_zone(game, kind, position));
            }
        }
        if let Some(position) = target.filter(|position| position.iter().any(|value| *value != 0.0))
        {
            game.special_power_at_location(id, name, position, true);
        }
        // The native break is per Team, including a failed location search.
        fired_team = team;
    }
    Some(())
}

pub(super) fn structure_bounds(game: &Skirmish, owner: usize) -> [[f32; 2]; 2] {
    let mut bounds = [[0.0; 2]; 2];
    let mut first = true;
    for id in game.team_membership.player_objects(owner) {
        if !game.entities[id].exists() || !game.attack_kind(id, "STRUCTURE") {
            continue;
        }
        let position = game.entities[id].position;
        if first {
            bounds = [position; 2];
            first = false;
        } else {
            for (axis, value) in position.into_iter().enumerate() {
                bounds[0][axis] = bounds[0][axis].min(value);
                bounds[1][axis] = bounds[1][axis].max(value);
            }
        }
    }
    bounds
}

fn cluster_target(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    enemy: usize,
) -> [f32; 3] {
    let label = match game.random_between(2) {
        1 => "Flank",
        2 => "Backdoor",
        _ => "Center",
    };
    let label = format!("{label}{}", state.start + 1);
    let goal = rules
        .map
        .waypoints
        .iter()
        .filter(|way| {
            way.labels
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&label))
        })
        .min_by(|left, right| {
            distance_squared(left.position, state.base_center)
                .total_cmp(&distance_squared(right.position, state.base_center))
        })
        .map_or_else(
            || {
                let bounds = structure_bounds(game, enemy);
                let sums = [bounds[0][0] + bounds[1][0], bounds[0][1] + bounds[1][1]];
                sums.map(|sum| sum / 2.0)
            },
            |way| way.position,
        );
    let offset = [
        goal[0] - state.base_center[0],
        goal[1] - state.base_center[1],
    ];
    let squared = offset.map(|value| value * value);
    let length = (squared[0] + squared[1]).sqrt();
    let position = if length > 0.0 {
        let offset = offset.map(|value| value / length * state.defenses.radius);
        [
            state.base_center[0] + offset[0],
            state.base_center[1] + offset[1],
        ]
    } else {
        state.base_center
    };
    [position[0], position[1], game.ground_height(position)]
}

fn target(
    game: &mut Skirmish,
    rules: &OpponentRules,
    state: &State,
    enemy: usize,
    power_type: &str,
    radius: f32,
) -> Option<[f32; 3]> {
    if matches!(
        power_type,
        "SPECIAL_CLUSTER_MINES" | "NUKE_SPECIAL_CLUSTER_MINES"
    ) {
        return Some(cluster_target(game, rules, state, enemy));
    }
    let mut bounds = structure_bounds(game, enemy);
    if bounds.iter().flatten().all(|value| *value == 0.0) {
        bounds = game.playable_extent;
    }
    let radius = radius.max(1.0);
    bounds[0][0] += radius;
    bounds[1][0] -= radius;
    let [low, high] = &mut bounds;
    for (low, high) in low.iter_mut().zip(high) {
        if *high < *low {
            let sum = *high + *low;
            let center = sum / 2.0;
            *low = center;
            *high = center;
        }
    }
    let counts = [0, 1].map(|axis| {
        ((bounds[1][axis] - bounds[0][axis]) / radius)
            .ceil()
            .to_i32()
            .expect("map extent fits source grid")
            .saturating_add(1)
            .min(10)
    });
    let reverse = game.random_between(3);
    let military = power_type != "SPECIAL_SNEAK_ATTACK";
    let mut best = None;
    let mut cash = -1;
    for x in 0..counts[0] {
        for y in 0..counts[1] {
            let x = if reverse & 1 != 0 { counts[0] - x } else { x };
            let y = if reverse & 2 != 0 { counts[1] - y } else { y };
            let position = [
                bounds[0][0]
                    + (bounds[1][0] - bounds[0][0]) * super::scripts::signed_real(x)
                        / super::scripts::signed_real(counts[0]),
                bounds[0][1]
                    + (bounds[1][1] - bounds[0][1]) * super::scripts::signed_real(y)
                        / super::scripts::signed_real(counts[1]),
            ];
            let value = target_value(game, enemy, position, 2.0 * radius, military);
            if value > cash {
                cash = value;
                best = Some(position);
            }
        }
    }
    let best = best?;
    cash = -1;
    let mut count = 0_i16;
    let mut result = [0.0; 2];
    for x in 0_i16..11 {
        for _ in 0..11 {
            // The pinned source uses x for both axes, including all eleven repeated y visits.
            let delta = f32::from(x - 5) * (radius / 10.0);
            let position = [best[0] + delta, best[1] + delta];
            let value = target_value(game, enemy, position, radius, military);
            if value > cash {
                cash = value;
                result = position;
                count = 1;
            } else if value == cash {
                result[0] += position[0];
                result[1] += position[1];
                count += 1;
            }
        }
    }
    if count > 1 {
        result[0] /= f32::from(count);
        result[1] /= f32::from(count);
    }
    (cash > -1).then(|| [result[0], result[1], game.ground_height(result)])
}

fn target_value(
    game: &Skirmish,
    owner: usize,
    center: [f32; 2],
    radius: f32,
    military: bool,
) -> i32 {
    let radius = radius.max(MIN_TARGET_VALUE_RADIUS);
    let mut cash = 0.0;
    for id in game.team_membership.player_objects(owner) {
        let actor = &game.entities[id];
        if !actor.exists()
            || military && game.attack_kind(id, "AIRCRAFT") && actor.is_airborne_target()
        {
            continue;
        }
        let squared = distance_squared(center, actor.position);
        if squared >= radius * radius {
            continue;
        }
        let factor = 1.0 - squared.sqrt() / (2.0 * radius);
        let mut value =
            crate::skirmish::progression::integer_real(game.build_cost(owner, actor.type_index));
        for kind in ["COMMANDCENTER", "FS_SUPERWEAPON"] {
            if game.attack_kind(id, kind) {
                value = if military { value / 10.0 } else { value * 5.0 };
            }
        }
        let hostile = game.attack_kind(id, "FS_BASE_DEFENSE")
            || game.attack_kind(id, "TECH_BASE_DEFENSE")
            || (game.attack_kind(id, "VEHICLE") || game.attack_kind(id, "INFANTRY"))
                && !game.attack_kind(id, "DOZER")
                && !game.attack_kind(id, "HARVESTER");
        if !military && hostile {
            let penalty = factor * value * 5.0;
            cash -= penalty;
        } else {
            cash += factor * value;
        }
    }
    cash.to_i32()
        .expect("source superweapon target value fits Int")
}

pub(super) fn closest_construction_zone(
    game: &Skirmish,
    kind: usize,
    location: [f32; 3],
) -> Option<[f32; 3]> {
    let angle = game.catalog[kind].placement_angle;
    let origin = [location[0], location[1]];
    // Native valid begins false and is only assigned inside the failed initial check.
    if game.placement_objects_clear(kind, origin, angle, true) {
        return None;
    }
    for span in (0_u16..400).step_by(20) {
        let offset = f32::from(span) / 2.0;
        for vertical in [false, true] {
            let mut last = None;
            for along in (0..=span).step_by(10) {
                let along = f32::from(along);
                let first = if vertical {
                    [origin[0] - offset, origin[1] - offset + along]
                } else {
                    [origin[0] - offset + along, origin[1] - offset]
                };
                if game.can_place_at_angle(kind, first, angle, true) {
                    return Some([first[0], first[1], location[2]]);
                }
                let second = if vertical {
                    [first[0] + f32::from(span), first[1]]
                } else {
                    [first[0], first[1] + f32::from(span)]
                };
                // There is no break after the second edge; the next iteration may replace valid.
                last = game
                    .can_place_at_angle(kind, second, angle, true)
                    .then_some(second);
            }
            if let Some(position) = last {
                return Some([position[0], position[1], location[2]]);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::{AiParameter, Faction, Kind, OpponentDifficulty, special_power};

    #[test]
    fn native_power_fire_consumes_one_scan_draw_and_one_provider_per_team() {
        use crate::skirmish::power_ocl;
        let mut game = crate::skirmish::tests::game();
        game.playable_extent = [[0.0, 0.0], [800.0, 600.0]];
        let rules = super::super::tests::rules(Vec::new());
        let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
        state.enemy = Some(0);
        for id in 0..game.entities.len() {
            if game.entities[id].owner == 0 {
                game.destroy_maintenance_object(id);
            }
        }
        game.process_update_destruction();
        let mut unit = crate::skirmish::tests::fixture_type(Faction::Gla, Kind::CommandCenter);
        crate::skirmish::tests::register_behavior(&mut unit, "OCLSpecialPower", 0x0100);
        let tag = unit.behavior_modules.last().unwrap().tag.clone();
        unit.special_powers.push(special_power::Rules {
            tag,
            name: "FixtureStrike".into(),
            power_type: "SPECIAL_ARTILLERY_BARRAGE".into(),
            required_science: String::new(),
            timer: special_power::Timer {
                reload_frames: 60,
                shared: false,
                public: false,
            },
            view_range: 0.0,
            radius_cursor_radius: 100.0,
            view_frames: 0,
            view_template: None,
            initiate_sound: String::new(),
            target_sound: "FixtureStrikeTarget".into(),
            module_initiate_sound: String::new(),
            academy_classification: "ACT_SUPERPOWER".into(),
            update_starts_attack: false,
            startup: special_power::Startup {
                paused: false,
                ready: true,
            },
            script_only: false,
        });
        unit.behavior.ocl_powers.push(power_ocl::Rules {
            power: "FixtureStrike".into(),
            location: power_ocl::Location::AtTarget,
            adjust_position: false,
            reference: String::new(),
            default: power_ocl::List {
                name: "EmptyStrikePayload".into(),
                nuggets: Vec::new(),
            },
            upgrades: Vec::new(),
        });
        let kind = game.catalog.len();
        game.catalog.push(unit);
        let first = game.spawn(kind, 1, [300.0, 200.0], true);
        let newest = game.spawn(kind, 1, [300.0, 400.0], true);
        game.tick = 30;
        let mut expected_random = game.random;
        let direction = crate::skirmish::startup::random_between(&mut expected_random, 3);
        // Empty enemy base: the coarse tie keeps the first visited corner; the
        // symmetric fine scan averages back to that corner, including source's x/x bug.
        let expected = [
            if direction & 1 == 0 { 100.0_f32 } else { 700.0 },
            if direction & 2 == 0 { 0.0_f32 } else { 600.0 },
            0.0,
        ];
        let call = super::super::tests::call(
            "SKIRMISH_FIRE_SPECIAL_POWER_AT_MOST_COST",
            vec![
                super::super::tests::parameter("<This Player>", 0),
                super::super::tests::parameter("FixtureStrike", 0),
            ],
        );
        assert!(fire(&mut game, &rules, &state, &call).is_some());
        assert_eq!(game.random, expected_random);
        assert_eq!(game.special_power_triggers.len(), 1);
        assert_eq!(game.special_power_triggers[0].object, newest);
        assert_eq!(
            game.special_power_ready_frame(newest, "FixtureStrike"),
            Some(90)
        );
        assert!(game.special_power_ready(first, "FixtureStrike"));
        let event = game
            .presentation
            .object_sounds
            .iter()
            .find(|event| event.name == "FixtureStrikeTarget")
            .unwrap();
        assert_eq!(event.position.map(f32::to_bits), expected.map(f32::to_bits));
        assert_eq!(event.object, newest);
    }

    #[test]
    fn targeting_values_discount_command_centers_and_penalize_sneak_attack_defenders() {
        let mut game = crate::skirmish::tests::game();
        let neutral = game.neutral_owner();
        let mut center = crate::skirmish::tests::fixture_type(Faction::Usa, Kind::CommandCenter);
        center.kind_of.push("COMMANDCENTER".into());
        center.cost = 2_000;
        let kind = game.catalog.len();
        game.catalog.push(center);
        let id = game.spawn(kind, neutral, [300.0; 2], true);
        assert_eq!(target_value(&game, neutral, [300.0; 2], 50.0, true), 200);
        assert_eq!(
            target_value(&game, neutral, [300.0; 2], 50.0, false),
            10_000
        );
        game.catalog[kind].kind_of = vec!["VEHICLE".into()];
        assert_eq!(
            target_value(&game, neutral, [300.0; 2], 50.0, false),
            -10_000
        );
        game.catalog[kind].kind_of.push("AIRCRAFT".into());
        game.entities[id].set_airborne_target(true);
        assert_eq!(target_value(&game, neutral, [300.0; 2], 50.0, true), 0);
    }

    #[test]
    fn readiness_caches_no_provider_then_uses_earliest_provider_ready_frame() {
        let mut game = crate::skirmish::tests::game();
        let rules = super::super::tests::rules(Vec::new());
        let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
        let parameter = |text: &str| AiParameter {
            text: text.into(),
            integer: 0,
            real: 0.0,
            position: None,
        };
        let call = AiCall {
            name: "SKIRMISH_SPECIAL_POWER_READY".into(),
            parameters: vec![parameter("<This Player>"), parameter("TestPower")],
        };
        let key = (0, 0, 0);
        assert_eq!(ready(&mut game, &mut state, &call, key), Some(false));
        // A newly defined template must precede its first instance; changing an
        // already spawned center would leave its native module state absent.
        let kind = game.catalog.len();
        game.catalog.push(crate::skirmish::tests::fixture_type(
            Faction::Gla,
            Kind::CommandCenter,
        ));
        game.catalog[kind]
            .special_powers
            .push(special_power::Rules {
                tag: "TestPower".into(),
                name: "TestPower".into(),
                power_type: "SPECIAL_SPY_SATELLITE".into(),
                required_science: "SCIENCE_Test".into(),
                timer: special_power::Timer {
                    reload_frames: 60,
                    shared: false,
                    public: false,
                },
                view_range: 0.0,
                radius_cursor_radius: 0.0,
                view_frames: 0,
                view_template: None,
                initiate_sound: String::new(),
                target_sound: String::new(),
                module_initiate_sound: String::new(),
                academy_classification: "ACT_NONE".into(),
                update_starts_attack: false,
                startup: special_power::Startup {
                    paused: false,
                    ready: false,
                },
                script_only: true,
            });
        crate::skirmish::tests::register_behavior(
            &mut game.catalog[kind],
            "SpecialAbility",
            0x0100,
        );
        game.catalog[kind].behavior_modules.last_mut().unwrap().tag = "TestPower".into();
        let id = game.spawn(kind, 1, [300.0; 2], true);
        game.players[1].sciences.push("SCIENCE_Test".into());
        game.set_special_power_ready_frame(id, "TestPower", 301);
        game.tick = 299;
        assert_eq!(ready(&mut game, &mut state, &call, key), Some(false));
        game.tick = 300;
        assert_eq!(ready(&mut game, &mut state, &call, key), Some(false));
        assert_eq!(state.power_conditions[&key], 301);
        game.tick = 301;
        assert_eq!(ready(&mut game, &mut state, &call, key), Some(true));
    }
}
