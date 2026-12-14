use super::*;
use crate::skirmish::Kind;

mod count_cache;
mod idle;
mod missing_area;
mod production_membership;
mod scheduler;
mod tech;
mod translated;

#[test]
fn scb_build_team_qualifies_same_faction_callers_and_never_captures_foreign_raw_names() {
    let mut game = super::super::tests::game();
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    // The shared synthetic catalogue calls every kind "Fixture". Native team
    // recipes resolve a unique ThingTemplate name, not its requested kind.
    game.catalog[infantry].name = "QualifiedInfantryFixture".into();
    let source = |foreign: bool| {
        let mut source = rules(Vec::new());
        for name in std::iter::once("SharedRecipe").chain(foreign.then_some("ForeignRecipe")) {
            let mut template = recipe();
            template.name = name.into();
            template.units[0].name = game.catalog[infantry].name.clone();
            source.factions[0].teams.push(template);
        }
        source
    };
    let first = source(true);
    let second = source(false);
    game.configure_opponent(first, 0, OpponentDifficulty::Hard)
        .unwrap();
    game.configure_opponent(second, 1, OpponentDifficulty::Easy)
        .unwrap();
    let population = game.entities.len();
    // Execute the later same-faction AI exactly as the update loop does, with
    // its retained state temporarily taken out of the game slot.
    let mut caller = game.opponents[1].take().unwrap();
    scripts::execute(
        &mut game,
        &caller.rules,
        &mut caller.state,
        &call("BUILD_TEAM", vec![parameter("SharedRecipe", 0)]),
        None,
    );
    assert_eq!(caller.state.requests.len(), 1);
    assert!(caller.state.requests[0].priority);
    assert!(
        caller.state.requests[0]
            .orders
            .iter()
            .all(|order| order.type_index == infantry)
    );
    assert!(
        game.opponents[0]
            .as_ref()
            .unwrap()
            .state
            .requests
            .is_empty(),
        "caller qualification must not build on first same-faction owner"
    );
    for name in ["ForeignRecipe", "InactiveBaseRecipe", "sharedrecipe"] {
        scripts::execute(
            &mut game,
            &caller.rules,
            &mut caller.state,
            &call("BUILD_TEAM", vec![parameter(name, 0)]),
            None,
        );
    }
    assert_eq!(caller.state.requests.len(), 1);
    assert!(
        game.opponents[0]
            .as_ref()
            .unwrap()
            .state
            .requests
            .is_empty(),
        "foreign raw name receives caller qualifier, not foreign owner qualifier"
    );
    assert!(caller.state.unsupported.is_empty());
    assert_eq!(
        game.entities.len(),
        population,
        "queueing must not invent completed units"
    );
    // Existing unqualified map prototypes cannot be captured by a qualified SCB
    // reference either; the distinct map-script dispatcher is unchanged.
    game.team_membership.add_prototype(1, "RawMapRecipe".into());
    scripts::execute(
        &mut game,
        &caller.rules,
        &mut caller.state,
        &call("BUILD_TEAM", vec![parameter("RawMapRecipe", 0)]),
        None,
    );
    assert!(caller.state.unsupported.is_empty());
    assert_eq!(caller.state.requests.len(), 1);
    scripts::execute(
        &mut game,
        &caller.rules,
        &mut caller.state,
        &call("BUILD_TEAM", Vec::new()),
        None,
    );
    assert_eq!(
        caller.state.unsupported,
        ["BUILD_TEAM"],
        "missing native parameter is not an absent valid target"
    );
    game.opponents[1] = Some(caller);
}

#[test]
fn skirmish_player_faction_compares_stored_side_case_and_native_missing_player_guard() {
    let mut game = super::super::tests::game();
    let source = rules(vec![script(
        "Side",
        vec![call(
            "SKIRMISH_PLAYER_FACTION",
            vec![
                parameter("<This Player>", 0),
                parameter("ChinaTankGeneral", 0),
            ],
        )],
        Vec::new(),
    )]);
    let mut state = State::new(&mut game, &source, 1, OpponentDifficulty::Easy, 0);
    game.players[1].faction = Faction::ChinaTank;
    for (stored, requested, expected) in [
        (Some("ChinaTankGeneral"), "ChinaTankGeneral", true),
        (Some("ChinaTankGeneral"), "China", false),
        (Some("ChinaTankGeneral"), "chinatankgeneral", false),
        (Some("AuthoredTankSide"), "AuthoredTankSide", true),
        (Some("AuthoredTankSide"), "ChinaTankGeneral", false),
        (None, "ChinaTankGeneral", false),
        (None, "", true),
    ] {
        game.players[1].side = stored.map(str::to_owned);
        let mut check = rules(vec![script(
            "Side",
            vec![call(
                "SKIRMISH_PLAYER_FACTION",
                vec![parameter("<This Player>", 0), parameter(requested, 0)],
            )],
            Vec::new(),
        )]);
        assert_eq!(
            scripts::conditions(&mut game, &check, &mut state, 0, None),
            Some(expected)
        );
        check.factions[0].scripts[0].conditions[0][0].parameters[0].text = "MissingPlayer".into();
        assert_eq!(
            scripts::conditions(&mut game, &check, &mut state, 0, None),
            Some(false)
        );
    }
}

#[test]
fn opponent_registration_accepts_distinct_profiles_and_rejects_invalid_registries() {
    let mut game = super::super::tests::game();
    // This checks registry validation only. Installed client regressions supply
    // the actual twelve source profiles and exercise paid General AI activity.
    let mut source = rules(Vec::new());
    for faction in [
        Faction::Usa,
        Faction::China,
        Faction::UsaSuperweapon,
        Faction::UsaLaser,
        Faction::UsaAirForce,
        Faction::ChinaTank,
        Faction::ChinaInfantry,
        Faction::ChinaNuke,
        Faction::GlaToxin,
        Faction::GlaDemolition,
        Faction::GlaStealth,
    ] {
        let mut profile = rules(Vec::new()).factions.remove(0);
        profile.faction = faction;
        profile.default_team = format!("team{}", faction.player_template());
        source.factions.push(profile);
    }
    game.configure_opponent(source, 1, OpponentDifficulty::Easy)
        .unwrap();
    assert_eq!(game.opponent_rules.as_ref().unwrap().factions.len(), 12);
    assert!(
        game.opponents[1].as_ref().unwrap().rules.factions
            [game.opponents[1].as_ref().unwrap().state.faction]
            .faction
            == Faction::Gla
    );
    let mut empty = rules(Vec::new());
    empty.factions.clear();
    let mut duplicate = rules(Vec::new());
    duplicate
        .factions
        .push(rules(Vec::new()).factions.remove(0));
    let mut neutral = rules(Vec::new());
    neutral.factions[0].faction = Faction::Civilian;
    let mut zero_rate = rules(Vec::new());
    zero_rate.teams_poor_rate = 0.0;
    for invalid in [empty, duplicate, neutral, zero_rate] {
        assert_eq!(
            game.configure_opponent(invalid, 1, OpponentDifficulty::Easy),
            Err("Invalid computer-player rules")
        );
    }
    let mut missing = rules(Vec::new());
    missing.factions[0].faction = Faction::Usa;
    assert_eq!(
        game.configure_opponent(missing, 1, OpponentDifficulty::Easy),
        Err("Missing computer faction")
    );
}

pub(super) fn parameter(text: &str, integer: i32) -> AiParameter {
    AiParameter {
        text: text.into(),
        integer,
        real: 0.0,
        position: None,
    }
}

pub(super) fn call(name: &str, parameters: Vec<AiParameter>) -> AiCall {
    AiCall {
        name: name.into(),
        parameters,
    }
}

fn script(name: &str, conditions: Vec<AiCall>, actions: Vec<AiCall>) -> AiScript {
    AiScript {
        name: name.into(),
        group: None,
        flags: 5,
        delay_frames: 0,
        conditions: vec![conditions],
        actions,
        false_actions: Vec::new(),
    }
}

pub(in crate::skirmish) fn rules(scripts: Vec<AiScript>) -> OpponentRules {
    OpponentRules {
        defense_extra_distance: 20.0,
        max_recruit_distance: 500.0,
        attack_priority_distance: 10.0,
        skirmish_group_fudge: 0.0,
        alert_range_modifier: 1.1,
        aggressive_range_modifier: 1.5,
        build_facilities: vec!["Fixture".into()],
        map: OpponentMap {
            areas: Vec::new(),
            waypoints: Vec::new(),
        },
        factions: vec![OpponentFaction {
            default_team: "teamSkirmishGLA".into(),
            defense_template: String::new(),
            faction: Faction::Gla,
            buildings: Vec::new(),
            gatherers: [5; 3],
            scripts,
            groups: Vec::new(),
            teams: Vec::new(),
        }],
        structure_seconds: 0.0,
        team_seconds: 10.0,
        wealthy: 7000,
        poor: 2000,
        structures_wealthy_rate: 2.0,
        structures_poor_rate: 0.6,
        teams_wealthy_rate: 2.0,
        teams_poor_rate: 0.6,
        team_resources_to_start: 0.1,
        rebuild_delay_seconds: 30,
        supply_center_safe_radius: 300.0,
    }
}

#[test]
fn timer_is_a_counter_and_decrements_before_conditions_until_minus_one() {
    let mut game = super::super::tests::game();
    let mut start = script(
        "Start",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "SET_TIMER",
            vec![parameter("Clock", 0), parameter("", 3)],
        )],
    );
    start.flags |= 2;
    let mut expired = script(
        "Expired",
        vec![
            call("TIMER_EXPIRED", vec![parameter("Clock", 0)]),
            call(
                "COUNTER",
                vec![parameter("Clock", 0), parameter("", 2), parameter("", 0)],
            ),
        ],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Ran", 0)],
        )],
    );
    expired.flags |= 2;
    let rules = rules(vec![start, expired]);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    for frame in 1..=3 {
        game.tick = frame;
        scripts::update(&mut game, &rules, &mut state);
        assert!(!state.counters.contains_key("Ran"));
    }
    game.tick = 4;
    scripts::update(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Ran"].value, 1);
    assert_eq!(state.counters["Clock"].value, 0);
    for frame in 5..=8 {
        game.tick = frame;
        scripts::update(&mut game, &rules, &mut state);
    }
    assert_eq!(state.counters["Clock"].value, -1);
    assert_eq!(state.counters["Ran"].value, 1);
}

#[test]
fn unknown_condition_executes_neither_branch_and_is_reported() {
    let mut game = super::super::tests::game();
    let action = || {
        call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Ran", 0)],
        )
    };
    let mut unknown = script(
        "Unknown",
        vec![call("UNPORTED_CONDITION", vec![])],
        vec![action()],
    );
    unknown.false_actions.push(action());
    let rules = rules(vec![unknown]);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    scripts::update(&mut game, &rules, &mut state);
    assert!(!state.counters.contains_key("Ran"));
    assert_eq!(state.unsupported, ["UNPORTED_CONDITION"]);
}

#[test]
fn enabling_a_name_enables_both_matching_group_and_script() {
    let mut game = super::super::tests::game();
    let mut guarded = script(
        "Shared",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "SET_COUNTER",
            vec![parameter("Ran", 0), parameter("", 1)],
        )],
    );
    guarded.flags = 4;
    guarded.group = Some(0);
    let mut rules = rules(vec![guarded]);
    rules.factions[0].groups.push(AiScriptGroup {
        name: "Shared".into(),
        active: false,
        subroutine: false,
    });
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    scripts::update(&mut game, &rules, &mut state);
    assert!(!state.counters.contains_key("Ran"));
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call("ENABLE_SCRIPT", vec![parameter("Shared", 0)]),
        None,
    );
    scripts::update(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Ran"].value, 1);
}

#[test]
fn team_generic_hook_ignores_global_gates_but_runs_once_per_team() {
    let mut game = super::super::tests::game();
    let mut generic = script(
        "Generic",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Ran", 0)],
        )],
    );
    generic.flags = 2 | 16; // Globally inactive, hard-only and one-shot.
    generic.delay_frames = 300;
    let mut rules = rules(vec![generic]);
    rules.factions[0].teams.push(AiTeam {
        recruitment: 0,
        home: None,
        singleton: false,
        attack_common_target: false,
        priority_success: 0,
        priority_failure: 0,
        execute_actions: false,
        destroyed_threshold: 1.0,
        aggression: 2,
        name: "Team".into(),
        units: vec![AiTeamUnit {
            name: "Fixture".into(),
            minimum: 1,
            maximum: 1,
        }],
        priority: 1,
        max_instances: 2,
        condition: String::new(),
        on_create: String::new(),
        on_idle: String::new(),
        on_destroyed: String::new(),
        generic_scripts: vec!["Generic".into()],
        initial_idle_frames: 0,
    });
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    state.enabled = 0;
    scripts::update(&mut game, &rules, &mut state);
    assert!(!state.counters.contains_key("Ran"));
    for _ in 0..2 {
        state.enabled = 2;
        teams::queue(&mut game, &rules, &mut state, 0, false);
    }
    state.enabled = 0;
    for team in &mut state.teams {
        game.team_membership.activate(team.native_instance.unwrap());
        team.members.push(3);
        team.scripts[0].next = 1000;
    }
    teams::update(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Ran"].value, 2);
    teams::update(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Ran"].value, 2);
}

#[test]
fn result_countdown_keeps_ai_production_but_blocks_global_scripts_and_player_orders() {
    let mut game = super::super::tests::game();
    let builder = game.type_for(1, super::super::Kind::Builder).unwrap();
    let center = game.entities[2].type_index;
    // The completed center supplies normal production during the result timer.
    game.catalog[center].energy = 1;
    game.update_power();
    game.catalog[builder].name = "Builder".into();
    game.catalog[center].name = "CommandCenter".into();
    game.catalog[center].buildable_objects = vec!["Builder".into()];
    game.train(2, builder).unwrap();
    for _ in 0..60 {
        game.step();
    }
    let mut rules = rules(vec![script(
        "Recruit",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Global", 0)],
        )],
    )]);
    rules.factions[0].buildings.push(AiBuilding {
        bounding_radius: 20.0,
        name: "CommandCenter".into(),
        position: [0.0; 2],
        angle: 0.0,
        rebuilds: 0,
        automatic: false,
    });
    rules.factions[0].teams.push(AiTeam {
        recruitment: 0,
        home: None,
        singleton: false,
        attack_common_target: false,
        name: "Builders".into(),
        units: vec![AiTeamUnit {
            name: "Builder".into(),
            minimum: 1,
            maximum: 1,
        }],
        // Equal to the default team: this queue must produce rather than recruit
        // the existing builders, so the end-game production assertion is valid.
        priority: 0,
        priority_success: 0,
        priority_failure: 0,
        max_instances: 1,
        execute_actions: false,
        condition: "Recruit".into(),
        on_create: String::new(),
        on_idle: String::new(),
        on_destroyed: String::new(),
        generic_scripts: Vec::new(),
        initial_idle_frames: 0,
        destroyed_threshold: 1.0,
        aggression: 2,
    });
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    teams::queue(&mut game, &rules, &mut state, 0, false);
    let owner = state.owner;
    game.opponents[owner] = Some(Opponent {
        rules: Arc::new(rules),
        state,
    });
    game.entities[0].health = 0.0;
    game.step();
    assert_eq!(game.outcome, Some(1));
    let ended_at = game.ended_at.unwrap();
    game.start_end_game_timer();
    let cash = game.players[1].cash;
    assert!(game.train(2, builder).is_err());
    assert!(game.move_to(3, [700.0, 400.0]).is_err());
    assert!(game.group_move_to(&[3], [700.0, 400.0], false).is_err());
    for _ in 0..120 {
        game.step();
    }
    assert_eq!(game.tick, ended_at + 120);
    // The existing paid unit completes, then the AI queues its team's unit
    // during the banner despite the disabled player-command entry points.
    assert_eq!(game.players[1].statistics.units_built, 2);
    assert_eq!(game.players[1].cash, cash - game.catalog[builder].cost);
    assert_eq!(game.entities[2].queue.len(), 1);
    assert_eq!(
        game.opponents[1].as_ref().unwrap().state.counters["Global"].value,
        1
    );
    game.step();
    assert_eq!(game.tick, ended_at + 120);
    assert_eq!(game.players[1].cash, cash - game.catalog[builder].cost);
    assert_eq!(game.players[1].statistics.units_built, 2);
}

fn supply_placement_game() -> Skirmish {
    let mut game = super::super::tests::game();
    let supply = game.type_for(1, Kind::SupplyCenter).unwrap();
    game.catalog[supply].name = "SupplyFixture".into();
    game.catalog[supply].kind_of.push("CASH_GENERATOR".into());
    // Supply warehouses are live map objects. Remove only the starting
    // buildings and units through GameLogic's deferred destruction.
    for id in 0..game.entities.len() {
        if !game.supplies.iter().any(|supply| supply.object == id) {
            game.destroy_maintenance_object(id);
        }
    }
    game.process_update_destruction();
    // AIPlayer::findSupplyCenter admits STRUCTURE + SUPPLY_SOURCE warehouses.
    for supply in &game.supplies {
        game.catalog[game.entities[supply.object].type_index]
            .kind_of
            .push("STRUCTURE".into());
    }
    game
}

fn supply_placement_rules() -> OpponentRules {
    let mut rules = rules(Vec::new());
    // Native baseCenter comes from the authored build list, even after sale.
    rules.factions[0].buildings.push(AiBuilding {
        bounding_radius: 0.0,
        name: "SupplyFixture".into(),
        position: [0.0; 2],
        angle: 0.0,
        rebuilds: 0,
        automatic: false,
    });
    rules
}

#[test]
fn supply_request_uses_native_fine_scan_first_legal_edge_position() {
    let mut game = supply_placement_game();
    let rules = supply_placement_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    // Right-hand warehouse [615,175], base [615,305], requested point [615,205].
    // BuildAssistant adds the computer's 30-unit bib: supply half-width55
    // plus warehouse16 requires separation greater than71 on either axis.
    // Span80's lower edge is only70 away; span100 first admits [565,255].
    construction::supply(&game, &mut state, "SupplyFixture", 10_000);
    let building = &state.buildings[0];
    assert_eq!(
        building.position.map(f32::to_bits),
        [565.0_f32.to_bits(), 255.0_f32.to_bits()]
    );
    let supply = game.type_for(1, super::super::Kind::SupplyCenter).unwrap();
    assert!(game.can_place_at_angle(supply, building.position, building.angle, true));
    assert!(!game.can_place_at_angle(supply, [615.0, 205.0], building.angle, true));
    assert!(building.priority);
}

#[test]
fn initial_supply_overlap_test_does_not_apply_the_fine_scans_terrain_option() {
    let mut game = supply_placement_game();
    let supply = game.type_for(1, super::super::Kind::SupplyCenter).unwrap();
    game.catalog[supply]
        .kind_of
        .retain(|kind| kind != "CANNOT_BUILD_NEAR_SUPPLIES");
    // The center is30 from a radius16 warehouse. A radius3 supply center's
    // native exit-area query is12, less than separation14, so it excludes
    // the warehouse; ordinary collision also fits. Terrain is the only veto.
    game.catalog[supply].geometry.major = 3.0;
    game.catalog[supply].geometry.minor = 3.0;
    game.catalog[supply].geometry_bounds.sphere_radius = 3.0;
    game.grid = crate::Grid::new(80, 60, [crate::Cell { x: 61, y: 20 }]).unwrap();
    let rules = supply_placement_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    assert!(game.placement_objects_clear(
        supply,
        [615.0, 205.0],
        game.catalog[supply].placement_angle,
        true
    ));
    construction::supply(&game, &mut state, "SupplyFixture", 10_000);
    let building = &state.buildings[0];
    assert_eq!(
        building.position.map(f32::to_bits),
        [615.0_f32.to_bits(), 205.0_f32.to_bits()]
    );
    assert!(!game.can_place_at_angle(supply, building.position, building.angle, true));
}

#[test]
fn original_supply_action_fits_enemy_offset_defense_at_retained_warehouse() {
    let mut game = supply_placement_game();
    let rules = supply_placement_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    construction::supply(&game, &mut state, "SupplyFixture", 10_000);
    let right = game
        .supplies
        .iter()
        .find(|supply| game.entities[supply.object].position[0] > 600.0)
        .unwrap()
        .object;
    assert_eq!(state.current_warehouse, Some(right));
    // A fresh search now prefers the left warehouse. Non-cash templates must
    // still use the retained right warehouse, even after it has no supplies.
    state.base_center = [185.0, 305.0];
    game.supplies
        .iter_mut()
        .find(|supply| supply.object == right)
        .unwrap()
        .boxes = 0;
    let center = game.type_for(0, Kind::CommandCenter).unwrap();
    // This enemy also obstructs the first warehouse-clear lower-edge point.
    game.spawn(center, 0, [750.0, 50.0], true);
    state.enemy = Some(0);
    let mut defense = crate::skirmish::tests::fixture_type(Faction::Usa, Kind::Defense);
    defense.name = "AmericaPatriotBattery".into();
    let defense_type = game.catalog.len();
    game.catalog.push(defense);
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call(
            "AI_PLAYER_BUILD_SUPPLY_CENTER",
            vec![
                parameter("<This Player>", 0),
                parameter("AmericaPatriotBattery", 0),
                parameter("", 25_000),
            ],
        ),
        None,
    );
    assert!(state.unsupported.is_empty());
    assert_eq!(state.current_warehouse, Some(right));
    assert_eq!(state.buildings[0].name, "AmericaPatriotBattery");
    assert!(
        state.buildings[0].position[0] > 400.0,
        "defense lost the retained warehouse"
    );
    // Source offset16 along [135,-125] gives [626.7401733,164.1294708].
    // Span100 still overlaps the warehouse's16 + computer bib55 on both axes.
    // Span120 scans paired lower/upper horizontal edges before vertical edges:
    // the last lower point overlaps the enemy's25 + bib55, but upper is clear.
    let point = state.buildings[0].position;
    assert_eq!(point.map(f32::to_bits), [0x442b_af5f, 0x4360_2125]);
    assert!(!game.can_place_at_angle(defense_type, [point[0], point[1] - 120.0], 0.0, true));
    assert!(!game.can_place_at_angle(defense_type, [point[0] - 10.0, point[1]], 0.0, true));
    assert!(game.can_place_at_angle(defense_type, point, 0.0, true));
    let cash_supply = state
        .buildings
        .iter()
        .find(|building| building.priority && building.name == "SupplyFixture")
        .unwrap();
    assert!(cash_supply.position[1] > 175.0);
    // A new cash-generator action really does select the other, funded depot.
    construction::supply(&game, &mut state, "SupplyFixture", 25_000);
    assert_ne!(state.current_warehouse, Some(right));
    assert!(state.current_warehouse.is_some());
}

#[test]
fn supply_search_preserves_native_double_threshold_comparison() {
    let mut game = supply_placement_game();
    let rules = supply_placement_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    for depot in &mut game.supplies {
        if game.entities[depot.object].position[0] > 600.0 {
            depot.boxes = 0;
        }
    }
    state.base_center = [185.0 + 41.641_327, 175.0];
    let center = game.type_for(0, Kind::CommandCenter).unwrap();
    game.spawn(center, 0, [219.0, 175.0], true);
    state.enemy = Some(0);
    // The two float products round equal. Native double0.4 retains the
    // positive difference and rejects this warehouse just over the boundary.
    construction::supply(&game, &mut state, "SupplyFixture", 10_000);
    assert_eq!(state.current_warehouse, None);
    assert!(!state.buildings.iter().any(|building| building.priority));
}

#[test]
fn supply_action_accepts_native_signed_minimum_cash() {
    let mut game = supply_placement_game();
    let rules = supply_placement_rules();
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    for depot in &mut game.supplies {
        depot.boxes = 0;
    }
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call(
            "AI_PLAYER_BUILD_SUPPLY_CENTER",
            vec![
                parameter("<This Player>", 0),
                parameter("SupplyFixture", 0),
                parameter("", -1),
            ],
        ),
        None,
    );
    assert!(state.unsupported.is_empty());
    assert!(state.current_warehouse.is_some());
    assert!(state.buildings[0].priority);
}

pub(super) fn recipe() -> AiTeam {
    AiTeam {
        recruitment: 0,
        home: None,
        singleton: false,
        attack_common_target: false,
        name: "Collectors".into(),
        units: vec![AiTeamUnit {
            name: "Fixture".into(),
            minimum: 1,
            maximum: 2,
        }],
        priority: 10,
        priority_success: 3,
        priority_failure: 4,
        max_instances: 2,
        execute_actions: true,
        condition: "Production".into(),
        on_create: String::new(),
        on_idle: String::new(),
        on_destroyed: "Destroyed".into(),
        generic_scripts: Vec::new(),
        initial_idle_frames: 30,
        destroyed_threshold: 0.5,
        aggression: 2,
    }
}

#[test]
fn production_actions_ignore_conditions_then_failed_minimum_disbands_without_killing_members() {
    let mut game = super::super::tests::game();
    let mut rules = rules(vec![script(
        "Production",
        vec![call("CONDITION_FALSE", vec![])],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Ran", 0)],
        )],
    )]);
    rules.factions[0].teams.push(recipe());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    teams::queue(&mut game, &rules, &mut state, 0, false);
    assert_eq!(state.counters["Ran"].value, 2);
    state.teams[0].members.push(3);
    lifecycle::check_building(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Ran"].value, 3);
    game.tick = 31;
    lifecycle::check_building(&mut game, &rules, &mut state);
    assert!(state.teams[0].deleted);
    assert!(state.build_queue.is_empty());
    assert!(state.teams[0].members.is_empty());
    assert!(game.entities[3].alive());
    assert_eq!(state.counters["Ran"].value, 3);
}

#[test]
fn destroyed_threshold_fires_once_and_changes_shared_template_priority() {
    let mut game = super::super::tests::game();
    let mut destroyed = script(
        "Destroyed",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "TEAM_DECREASE_PRIORITY",
            vec![parameter("<This Team>", 0)],
        )],
    );
    destroyed.flags |= 32;
    let mut rules = rules(vec![destroyed]);
    rules.factions[0].teams.push(recipe());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    let kind = game.type_for(1, super::super::Kind::Builder).unwrap();
    let members: Vec<_> = (0..4)
        .map(|_| game.spawn(kind, 1, [600.0, 400.0], true))
        .collect();
    let mut team = Team::new(Some(0), 0, 1);
    team.members = members;
    let native = game.team_membership.create_team(state.team_prototypes[0]);
    team.native_instance = Some(native);
    for &member in &team.members {
        game.team_membership.set_team(member, Some(native));
    }
    game.team_membership.activate(native);
    state.teams.push(team);
    lifecycle::update_states(&mut game, &rules, &mut state);
    game.entities[state.teams[0].members[0]].set_effectively_dead(true);
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert_eq!(state.priorities[0], 10);
    game.entities[state.teams[0].members[1]].set_effectively_dead(true);
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert_eq!(state.priorities[0], 6);
    game.entities[state.teams[0].members[2]].set_effectively_dead(true);
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert_eq!(state.priorities[0], 6);
}

fn supply_entry(game: &mut Skirmish, state: &mut State, current: i32) -> usize {
    let kind = game.type_for(1, super::super::Kind::SupplyCenter).unwrap();
    let center = game.spawn(kind, 1, [615.0, 235.0], true);
    state.buildings.push(Building {
        name: "Supply".into(),
        position: [615.0, 235.0],
        angle: 0.0,
        remaining: 0,
        automatic: false,
        priority: false,
        object: Some(center),
        destroyed_at: None,
        supply: Some(SupplyQuota {
            desired: 1,
            current,
        }),
    });
    center
}

#[test]
fn loose_collector_is_recruited_without_spending_and_lost_collector_is_replaced() {
    let mut game = super::super::tests::game();
    let mut rules = rules(Vec::new());
    rules.factions[0].gatherers = [0; 3];
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    let center = supply_entry(&mut game, &mut state, 0);
    let cash = game.players[1].cash;
    game.entities[3].ai.supply.force_wanting = true;
    collectors::queue(&mut game, &rules, &mut state);
    assert_eq!(game.players[1].cash, cash);
    assert!(state.build_queue.is_empty());
    assert!(
        game.entities[3].ai.supply.preferred_dock
            == Some(super::super::economy::DockTarget::Center(center))
    );
    assert!(matches!(
        game.entities[3].ai.order,
        super::super::Order::ReturnSupply
    ));
    game.entities[3].health = 0.0;
    collectors::queue(&mut game, &rules, &mut state);
    assert_eq!(state.buildings[0].supply.as_ref().unwrap().current, 0);
    collectors::queue(&mut game, &rules, &mut state);
    assert_eq!(state.build_queue.len(), 1);
    assert_eq!(game.players[1].cash, cash - 200);
    collectors::queue(&mut game, &rules, &mut state);
    assert_eq!(game.players[1].cash, cash - 200);
    assert_eq!(game.entities[center].queue.len(), 1);
}

#[test]
fn ordinary_worker_is_not_recruited_and_free_collector_order_costs_nothing() {
    let mut game = super::super::tests::game();
    let rules = rules(Vec::new());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    let center = supply_entry(&mut game, &mut state, -1);
    let cash = game.players[1].cash;
    collectors::queue(&mut game, &rules, &mut state);
    assert!(matches!(
        game.entities[3].ai.order,
        super::super::Order::Idle
    ));
    assert_eq!(game.players[1].cash, cash);
    assert!(game.entities[center].queue.is_empty());
    assert_eq!(state.build_queue.len(), 1);
    assert_eq!(
        state.requests[state.build_queue[0]].orders[0].producer,
        Some(center)
    );
    let owner = state.owner;
    game.opponents[owner] = Some(Opponent {
        rules: Arc::new(rules),
        state,
    });
    let kind = game.type_for(1, super::super::Kind::Builder).unwrap();
    let collector = game.spawn_produced_unit(center, kind, true).unwrap();
    assert!(matches!(
        game.entities[collector].ai.order,
        super::super::Order::Exit(_)
    ));
    assert!(
        game.entities[collector].ai.supply.preferred_dock
            == Some(super::super::economy::DockTarget::Center(center))
    );
    let state = &game.opponents[1].as_ref().unwrap().state;
    assert_eq!(state.buildings[0].supply.as_ref().unwrap().current, 1);
    assert_eq!(state.requests[0].orders[0].remaining, 0);
    let state = &mut game.opponents[1].as_mut().unwrap().state;
    state.buildings[0].supply.as_mut().unwrap().desired = 2;
    state.requests[0].orders[0].remaining = 1;
    state.requests[0].orders[0].producer = Some(center);
    let paid = game.spawn_produced_unit(center, kind, false).unwrap();
    assert!(matches!(
        game.entities[paid].ai.order,
        super::super::Order::ReturnSupply
    ));
    assert!(game.entities[paid].ai.ignored_producer.is_none());
}

#[test]
fn paid_command_center_worker_finishes_exit_as_a_builder() {
    let mut game = super::super::tests::game();
    let worker_type = game.type_for(1, super::super::Kind::Builder).unwrap();
    let worker = game.spawn_produced_unit(2, worker_type, false).unwrap();
    for _ in 0..300 {
        game.step();
    }
    assert!(matches!(
        game.entities[worker].ai.order,
        super::super::Order::Idle
    ));
    assert_eq!(game.entities[worker].cargo, 0);
    assert!(game.entities[worker].ai.supply.preferred_dock.is_none());
}

#[test]
fn random_timers_use_native_rng_bounds_and_seconds_conversion() {
    let mut game = super::super::tests::game();
    let rules = rules(Vec::new());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    let random = game.random;
    let equal = call(
        "SET_RANDOM_TIMER",
        vec![parameter("Equal", 0), parameter("", 17), parameter("", 17)],
    );
    scripts::execute(&mut game, &rules, &mut state, &equal, None);
    assert_eq!(game.random, random);
    assert_eq!(state.counters["Equal"].value, 17);
    let mut expected_random = random;
    let draw = crate::skirmish::startup::random_value(&mut expected_random);
    let ranged = call(
        "SET_RANDOM_TIMER",
        vec![parameter("Frames", 0), parameter("", 20), parameter("", 29)],
    );
    scripts::execute(&mut game, &rules, &mut state, &ranged, None);
    assert_eq!(game.random, expected_random);
    assert_eq!(
        state.counters["Frames"].value,
        20 + i32::try_from(draw % 10).unwrap()
    );
    let mut seconds = parameter("", 0);
    seconds.real = 0.035;
    let mut same = parameter("", 0);
    same.real = 0.035;
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call(
            "SET_RANDOM_MSEC_TIMER",
            vec![parameter("Seconds", 0), seconds, same],
        ),
        None,
    );
    assert_eq!(game.random, expected_random);
    assert_eq!(state.counters["Seconds"].value, 2);
    assert!(state.counters["Seconds"].countdown);
}

#[test]
fn expired_team_counts_pending_factory_before_later_factory_validation() {
    let mut game = super::super::tests::game();
    let mut rules = rules(Vec::new());
    rules.factions[0].teams.push(recipe());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    teams::queue(&mut game, &rules, &mut state, 0, false);
    state.requests[0]
        .orders
        .iter_mut()
        .find(|order| order.required)
        .unwrap()
        .producer = Some(2);
    game.entities[2].health = 0.0;
    game.tick = 31;
    lifecycle::check_building(&mut game, &rules, &mut state);
    assert!(matches!(state.requests[0].phase, RequestPhase::Building));
    teams::update(&mut game, &rules, &mut state);
    assert!(matches!(state.requests[0].phase, RequestPhase::Building));
    assert!(
        state.requests[0]
            .orders
            .iter()
            .all(|order| order.producer.is_none())
    );
    lifecycle::check_building(&mut game, &rules, &mut state);
    assert!(state.teams[0].deleted);
}

#[test]
fn singleton_build_requests_share_members_without_discarding_other_pending_production() {
    let mut game = super::super::tests::game();
    let mut rules = rules(Vec::new());
    let mut singleton = recipe();
    singleton.singleton = true;
    rules.factions[0].teams.push(singleton);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    teams::queue(&mut game, &rules, &mut state, 0, true);
    teams::queue(&mut game, &rules, &mut state, 0, true);
    assert_eq!(state.teams.len(), 1);
    assert_eq!(state.requests.len(), 2);
    state.teams[0].members.push(3);
    game.team_membership
        .set_team(3, state.teams[0].native_instance);
    teams::queue(&mut game, &rules, &mut state, 0, true);
    assert_eq!(state.requests.len(), 2);
    state.requests[1].phase = RequestPhase::Ready;
    state.ready_queue.push(1);
    lifecycle::check_ready(&mut game, &rules, &mut state);
    assert!(
        game.team_membership
            .active(state.teams[0].native_instance.unwrap())
    );
    assert!(matches!(state.requests[0].phase, RequestPhase::Building));
    assert!(!state.requests[0].orders.is_empty());
    game.move_to(3, [700.0, 400.0]).unwrap();
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call("TEAM_STOP_AND_DISBAND", vec![parameter("Collectors", 0)]),
        None,
    );
    assert!(matches!(
        game.entities[3].ai.order,
        super::super::Order::Idle
    ));
    assert!(game.entities[3].alive());
    assert!(state.teams[0].members.is_empty());
    teams::queue(&mut game, &rules, &mut state, 0, true);
    assert_eq!(state.teams.len(), 1);
    assert_eq!(state.requests.len(), 3);
}

#[test]
fn dormant_computer_reset_does_not_consume_logic_rng() {
    let mut game = super::super::tests::game();
    let mut periodic = script("Periodic", vec![call("CONDITION_TRUE", vec![])], Vec::new());
    periodic.delay_frames = 30;
    let rules = rules(vec![periodic]);
    let state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    let owner = state.owner;
    let rules = Arc::new(rules);
    game.opponent_rules = Some(Arc::clone(&rules));
    game.slots[owner].difficulty = Some(OpponentDifficulty::Hard);
    game.opponents[owner] = Some(Opponent { rules, state });
    game.occupied[1] = false;
    let random = game.random;
    game.reset_opponent();
    assert_eq!(game.random, random);
    game.occupied[1] = true;
    game.reset_opponent();
    assert_ne!(game.random, random);
}

#[test]
fn three_computers_query_each_other_recursively_before_committing_enemy_choices() {
    use crate::skirmish::{PlayerSlot, PlayerStart};
    let mut game = super::super::tests::game();
    game.layout.starts = [
        [100.0, 100.0],
        [500.0, 100.0],
        [500.0, 500.0],
        [100.0, 500.0],
    ]
    .into_iter()
    .map(|position| PlayerStart {
        position,
        rally: None,
    })
    .collect();
    let slots = (0..4)
        .map(|owner| PlayerSlot {
            faction: Some(Faction::Gla),
            occupied: true,
            difficulty: (owner > 0).then_some(OpponentDifficulty::Easy),
            team: None,
            start: Some(owner),
            color: Some(owner),
        })
        .collect();
    game.reset_slots(slots).unwrap();
    let rules = Arc::new(rules(Vec::new()));
    for owner in 1..4 {
        let mut state = State::new(&mut game, &rules, owner, OpponentDifficulty::Easy, 0);
        state.base_center = game.player_start(owner).unwrap().position;
        game.opponents[owner] = Some(Opponent {
            rules: Arc::clone(&rules),
            state,
        });
    }
    // Querying AI1 recursively lets AI3 choose human0, then AI2 choose AI1.
    // Native anti-ganging and retaliation costs therefore send AI1 to AI2.
    assert_eq!(game.ai_enemy(1), Some(2));
    assert_eq!(game.ai_enemy(2), Some(1));
    assert_eq!(game.ai_enemy(3), Some(0));
    for owner in 1..4 {
        assert_eq!(
            game.opponents[owner]
                .as_ref()
                .unwrap()
                .state
                .next_enemy_check,
            150
        );
    }
    for actor in &mut game.entities {
        if actor.owner == 2 {
            actor.health = 0.0;
        }
    }
    game.tick = 149;
    assert_eq!(game.ai_enemy(1), Some(2));
    game.tick = 150;
    assert_ne!(game.ai_enemy(1), Some(2));
}

#[test]
fn configured_ai_can_resume_after_a_sandbox_reset_with_new_difficulty() {
    let mut game = super::super::tests::game();
    game.opponent_rules = Some(Arc::new(rules(Vec::new())));
    game.reset_sandbox(Faction::Gla).unwrap();
    assert!(game.opponents[1].is_none());
    game.reset_with_difficulty(Faction::Gla, Faction::Gla, OpponentDifficulty::Hard)
        .unwrap();
    assert!(matches!(
        game.opponents[1].as_ref().unwrap().difficulty(),
        OpponentDifficulty::Hard
    ));
    assert!(matches!(
        game.slots[1].difficulty,
        Some(OpponentDifficulty::Hard)
    ));
}

#[test]
fn chinook_evacuation_activates_an_inactive_team_and_schedules_creation_once() {
    let (mut game, host) = crate::skirmish::chinook::tests::aircraft();
    let mut created = script(
        "Created",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("CreatedCount", 0)],
        )],
    );
    created.flags |= 32;
    let mut rules = rules(vec![created]);
    let mut template = recipe();
    template.on_create = "Created".into();
    template.on_destroyed.clear();
    rules.factions[0].teams.push(template);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    let native = game.team_membership.create_team(state.team_prototypes[0]);
    let mut team = Team::new(Some(0), 0, 1);
    team.native_instance = Some(native);
    team.members.push(host);
    game.team_membership.set_team(host, Some(native));
    state.teams.push(team);
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert!(!state.counters.contains_key("CreatedCount"));
    game.set_chinook_state(
        host,
        crate::skirmish::chinook::Phase::EvacTakeoff,
        None,
        None,
        crate::skirmish::ai_goals::COMMAND_FROM_AI,
    );
    assert!(game.team_membership.active(native));
    assert!(!state.counters.contains_key("CreatedCount"));
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert_eq!(state.counters["CreatedCount"].value, 1);
    game.set_chinook_state(
        host,
        crate::skirmish::chinook::Phase::EvacTakeoff,
        None,
        None,
        crate::skirmish::ai_goals::COMMAND_FROM_AI,
    );
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert_eq!(state.counters["CreatedCount"].value, 1);
}

#[test]
fn pilot_returns_once_to_actual_ai_build_list_center_without_reissuing_after_idle() {
    use crate::skirmish::{pilot_find_vehicle, veterancy_crate};
    let mut game = crate::skirmish::tests::game();
    game.slots[1].difficulty = Some(OpponentDifficulty::Hard);
    let unit = &mut game.catalog[5];
    unit.ai.acquisition = 0;
    unit.behavior.veterancy_crates.push(veterancy_crate::Rules {
        restrictions: veterancy_crate::Restrictions {
            required: vec!["VEHICLE".into()],
            forbidden: Vec::new(),
            forbid_owner: false,
            building_pickup: false,
            human_only: false,
            science: None,
        },
        effect_range: 0.0,
        adds_owner_veterancy: false,
        is_pilot: true,
        allow_multi_pickup: false,
        execute_fx: String::new(),
    });
    crate::skirmish::tests::register_behavior(unit, "VeterancyCrateCollide", 0x10);
    unit.behavior
        .pilot_find_vehicle
        .push(pilot_find_vehicle::Rules {
            scan_frames: 30,
            scan_range: 1.0,
            min_health: 0.5,
        });
    crate::skirmish::tests::register_update(unit, "PilotFindVehicleUpdate");
    let pilot = game.spawn(5, 1, [300.0, 200.0], true);
    assert!(game.pilot_ai_base_center(1).is_none());
    let mut rules = rules(Vec::new());
    rules.factions[0].buildings.push(AiBuilding {
        bounding_radius: 20.0,
        name: game.catalog[0].name.clone(),
        position: [0.0; 2],
        angle: 0.0,
        rebuilds: 0,
        automatic: false,
    });
    let state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    let expected = [state.base_center[0], state.base_center[1], 0.0];
    game.opponents[1] = Some(Opponent {
        rules: Arc::new(rules),
        state,
    });
    assert_eq!(
        game.pilot_ai_base_center(1).unwrap().map(f32::to_bits),
        expected.map(f32::to_bits)
    );
    assert_eq!(game.update_pilot_find_vehicle(pilot, 0), 30);
    assert!(matches!(
        game.entities[pilot].ai.order,
        crate::skirmish::Order::Move(_)
    ));
    assert_eq!(
        game.entities[pilot].ai_goal_position().map(f32::to_bits),
        expected.map(f32::to_bits)
    );
    game.native_idle_from(pilot, crate::skirmish::ai_goals::COMMAND_FROM_AI);
    let revision = game.entities[pilot].ai.command_revision();
    assert_eq!(game.update_pilot_find_vehicle(pilot, 0), 30);
    assert!(game.entities[pilot].ai_idle());
    assert_eq!(game.entities[pilot].ai.command_revision(), revision);
}

#[test]
fn science_notification_is_consumed_by_first_ai_condition() {
    let mut game = super::super::tests::game();
    let consumer = |name| {
        script(
            name,
            vec![call(
                "PLAYER_ACQUIRED_SCIENCE",
                vec![
                    parameter("<This Player>", 0),
                    parameter("SCIENCE_DaisyCutter", 0),
                ],
            )],
            vec![call(
                "INCREMENT_COUNTER",
                vec![parameter("", 1), parameter("Consumed", 0)],
            )],
        )
    };
    let rules = rules(vec![consumer("First"), consumer("Second")]);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    game.players[1]
        .acquired_sciences
        .push("SCIENCE_DaisyCutter".into());
    scripts::update(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Consumed"].value, 1);
    assert!(game.players[1].acquired_sciences.is_empty());
    scripts::update(&mut game, &rules, &mut state);
    assert_eq!(state.counters["Consumed"].value, 1);
}

#[test]
fn subroutine_call_respects_activation_difficulty_delay_and_one_shot() {
    let mut game = super::super::tests::game();
    let invoke = call("CALL_SUBROUTINE", vec![parameter("Expand", 0)]);
    let mut expand = script(
        "Expand",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Expansions", 0)],
        )],
    );
    expand.flags |= 32 | 2;
    expand.delay_frames = 30;
    let rules = rules(vec![expand]);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    state.scripts[0].next = 30;
    scripts::execute(&mut game, &rules, &mut state, &invoke, None);
    assert!(!state.counters.contains_key("Expansions"));
    game.tick = 30;
    state.difficulty = OpponentDifficulty::Hard;
    scripts::execute(&mut game, &rules, &mut state, &invoke, None);
    assert!(!state.counters.contains_key("Expansions"));
    state.difficulty = OpponentDifficulty::Easy;
    scripts::execute(&mut game, &rules, &mut state, &invoke, None);
    assert_eq!(state.counters["Expansions"].value, 1);
    game.tick = 60;
    scripts::execute(&mut game, &rules, &mut state, &invoke, None);
    assert_eq!(state.counters["Expansions"].value, 1);
}

#[test]
fn ai_power_ratio_preserves_zero_consumption_and_sabotage() {
    let mut game = super::super::tests::game();
    let rules = rules(vec![
        script(
            "Power",
            vec![call(
                "PLAYER_POWER_COMPARE_PERCENT",
                vec![
                    parameter("<This Player>", 0),
                    parameter("", 3),
                    parameter("", 200),
                ],
            )],
            Vec::new(),
        ),
        script(
            "Powered",
            vec![call(
                "PLAYER_HAS_POWER",
                vec![parameter("<This Player>", 0)],
            )],
            Vec::new(),
        ),
    ]);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    game.players[1].energy.production = 2.0;
    game.players[1].energy.consumption = 0.0;
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(true)
    );
    game.players[1].energy.consumption = 2.0;
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 0, None),
        Some(false)
    );
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 1, None),
        Some(true)
    );
    game.players[1].energy.sabotaged_until = 30;
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 1, None),
        Some(false)
    );
    game.tick = 30;
    assert_eq!(
        scripts::conditions(&mut game, &rules, &mut state, 1, None),
        Some(true)
    );
}

#[test]
fn sell_everything_filters_faction_structures_without_selling_captured_tech() {
    use crate::skirmish::{Kind, maintenance};
    let mut game = super::super::tests::game();
    let rules = rules(Vec::new());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    let mut factory = super::super::tests::fixture_type(Faction::Gla, Kind::Factory);
    factory.kind_of.push("FS_FACTORY".into());
    factory.maintenance.kind_flags |= maintenance::MaintenanceRules::UNSELLABLE;
    let kind = game.catalog.len();
    game.catalog.push(factory);
    let building = game.spawn(kind, 1, [400.0, 200.0], true);
    let foundation = game.spawn(kind, 1, [400.0, 300.0], false);
    let other = game.spawn(kind, 0, [200.0, 200.0], true);
    let tech = game.spawn(3, 1, [450.0, 350.0], true);
    scripts::execute(
        &mut game,
        &rules,
        &mut state,
        &call(
            "PLAYER_SELL_EVERYTHING",
            vec![parameter("<This Player>", 0)],
        ),
        None,
    );
    assert!(game.entities[building].selling());
    assert!(game.entities[foundation].selling());
    assert!(!game.entities[other].selling());
    assert!(!game.entities[tech].selling());
}

pub(super) fn register_button(game: &mut Skirmish, name: &str, upgrade: Option<&str>) -> usize {
    let id = game.command_buttons.buttons.len();
    game.command_buttons
        .buttons
        .push(crate::skirmish::command_button_hunt::Button {
            name: name.into(),
            command: if upgrade.is_some() {
                crate::skirmish::command_button_hunt::Command::ObjectUpgrade
            } else {
                crate::skirmish::command_button_hunt::Command::Other
            },
            weapon_slot: 0,
            power: None,
            upgrade: upgrade.map(str::to_owned),
            needs_object: false,
        });
    id
}

fn bind_team(game: &mut Skirmish, state: &mut State, team: usize) {
    let template = state.teams[team].template.unwrap();
    let native = game
        .team_membership
        .create_team(state.team_prototypes[template]);
    state.teams[team].native_instance = Some(native);
    for &id in state.teams[team].members.iter().rev() {
        game.team_membership.set_team(id, Some(native));
    }
    game.team_membership.activate(native);
}

#[test]
fn team_entered_area_requires_last_arrival_and_clears_at_native_team_state_phase() {
    let mut game = crate::skirmish::tests::game();
    let mut rules = rules(Vec::new());
    rules.factions[0].teams.push(recipe());
    rules.map.areas.push(AiArea {
        name: "CombatZone".into(),
        points: vec![
            [400.0, 250.0],
            [600.0, 250.0],
            [600.0, 450.0],
            [400.0, 450.0],
        ],
    });
    let rules = std::sync::Arc::new(rules);
    game.opponent_rules = Some(rules.clone());
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    let kind = game.type_for(1, Kind::Infantry).unwrap();
    let first = game.spawn(kind, 1, [300.0, 300.0], true);
    let second = game.spawn(kind, 1, [300.0, 350.0], true);
    state.teams.push(Team::new(Some(0), 0, 0));
    state.teams[0].members = vec![first, second];
    bind_team(&mut game, &mut state, 0);
    let condition = call(
        "TEAM_ENTERED_AREA_ENTIRELY",
        vec![
            parameter("<This Team>", 0),
            parameter("CombatZone", 0),
            parameter("", 3),
        ],
    );
    game.tick = 10;
    game.set_object_position(first, [500.0, 300.0, 0.0]);
    assert_eq!(
        teams::condition(&game, &rules, &state, &condition, Some(0)),
        Some(false)
    );
    game.set_object_position(second, [500.0, 350.0, 0.0]);
    assert_eq!(
        teams::condition(&game, &rules, &state, &condition, Some(0)),
        Some(true)
    );
    game.tick += 1;
    assert_eq!(
        teams::condition(&game, &rules, &state, &condition, Some(0)),
        Some(true)
    );
    lifecycle::update_states(&mut game, &rules, &mut state);
    assert_eq!(
        teams::condition(&game, &rules, &state, &condition, Some(0)),
        Some(false)
    );
}

#[test]
fn native_trigger_history_retains_old_coordinate_exit_and_five_area_capacity() {
    let mut game = crate::skirmish::tests::game();
    let mut rules = rules(Vec::new());
    for index in 0..6 {
        rules.map.areas.push(AiArea {
            name: format!("Nested{index}"),
            points: vec![
                [400.0, 250.0],
                [600.0, 250.0],
                [600.0, 450.0],
                [400.0, 450.0],
            ],
        });
    }
    game.opponent_rules = Some(std::sync::Arc::new(rules));
    let kind = game.type_for(1, Kind::Infantry).unwrap();
    let actor = game.spawn(kind, 1, [300.0, 300.0], true);
    game.tick = 10;
    game.set_object_position(actor, [500.0, 300.0, 0.0]);
    assert!(game.trigger_state.entered(actor, 4, game.tick));
    assert!(!game.trigger_state.inside(actor, 5));
    game.tick = 11;
    game.set_object_position(actor, [700.0, 300.0, 0.0]);
    // Object's exit test uses its stored old integer position.
    assert!(game.trigger_state.inside(actor, 0));
    assert!(!game.trigger_state.entered(actor, 0, game.tick));
    game.tick = 12;
    game.set_object_position(actor, [701.0, 300.0, 0.0]);
    assert!(!game.trigger_state.inside(actor, 0));
}

#[test]
fn all_ai_slot_zero_runs_native_scripts_and_returns_to_human_on_reset() {
    let mut game = super::super::tests::game();
    let mut own_slot = script(
        "OwnSlot",
        vec![call("CONDITION_TRUE", vec![])],
        vec![call(
            "INCREMENT_COUNTER",
            vec![parameter("", 1), parameter("Ran", 0)],
        )],
    );
    // Native script difficulty flags: this callback applies to Easy, Normal and Hard.
    own_slot.flags |= 8 | 16;
    let mut source = rules(vec![own_slot]);
    assert!(
        game.players[..2]
            .iter()
            .all(|player| player.faction == Faction::Gla)
    );
    for faction in [Faction::Usa, Faction::China] {
        let mut side = rules(Vec::new()).factions.remove(0);
        side.faction = faction;
        source.factions.push(side);
    }
    game.configure_opponent(source, 0, OpponentDifficulty::Hard)
        .unwrap();
    let mut slots = game.slots.clone();
    slots[1].difficulty = Some(OpponentDifficulty::Easy);
    game.reset_slots(slots.clone()).unwrap();
    game.update_opponent_scripts();
    for owner in 0..2 {
        assert!(game.player_active(owner));
        assert_eq!(
            game.opponents[owner].as_ref().unwrap().state.counters["Ran"].value,
            1
        );
    }
    slots[0].difficulty = None;
    game.reset_slots(slots).unwrap();
    let random = game.random;
    assert!(game.opponents[0].is_none());
    assert!(game.ai_enemy(0).is_none());
    assert_eq!(game.random, random);
    game.update_opponent_scripts();
    assert!(game.opponents[0].is_none());
    assert_eq!(
        game.opponents[1].as_ref().unwrap().state.counters["Ran"].value,
        1
    );
}

#[test]
fn generic_team_scripts_follow_prototype_then_newest_instance_order() {
    let mut game = crate::skirmish::tests::game();
    let counter_is = |value| {
        call(
            "COUNTER",
            vec![
                parameter("Order", 0),
                parameter("", 2),
                parameter("", value),
            ],
        )
    };
    let set_counter = |value| {
        call(
            "SET_COUNTER",
            vec![parameter("Order", 0), parameter("", value)],
        )
    };
    let first = script(
        "First",
        vec![counter_is(0)],
        vec![
            call("TEAM_STOP", vec![parameter("<This Team>", 0)]),
            set_counter(1),
        ],
    );
    let second = script("Second", vec![counter_is(1)], vec![set_counter(2)]);
    let mut rules = rules(vec![first, second]);
    for name in ["First", "Second"] {
        let mut template = recipe();
        template.name = name.into();
        template.generic_scripts = vec![name.into()];
        rules.factions[0].teams.push(template);
    }
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Easy, 0);
    state.enabled = 0;
    let kind = game.type_for(1, Kind::Infantry).unwrap();
    let mut actors = Vec::new();
    // Creation order deliberately differs from native prototype/instance order:
    // Second, older First, newest First. Only the first First hook can stop.
    for (template, point) in [
        (1, [300.0, 300.0]),
        (0, [350.0, 300.0]),
        (0, [400.0, 300.0]),
    ] {
        let actor = game.spawn(kind, 1, point, true);
        game.set_order(actor, crate::skirmish::Order::Guard(point));
        actors.push(actor);
        let index = state.teams.len();
        let mut team = Team::new(Some(template), 0, rules.factions[0].scripts.len());
        team.members.push(actor);
        state.teams.push(team);
        bind_team(&mut game, &mut state, index);
    }
    teams::update(&mut game, &rules, &mut state);
    assert_eq!(
        state.counters["Order"].value, 2,
        "Second prototype sees First's actual script side effect"
    );
    assert!(
        matches!(
            game.entities[actors[2]].ai.order,
            crate::skirmish::Order::Idle
        ),
        "newest First instance executes before its older sibling"
    );
    assert!(matches!(
        game.entities[actors[1]].ai.order,
        crate::skirmish::Order::Guard(_)
    ));
}

#[test]
fn snapshot_restores_ai_script_timers_and_scheduled_decision_state() {
    use crate::skirmish::persistence;
    let setup = || {
        let mut game = super::super::tests::game();
        let mut begin = script(
            "SaveTimer",
            vec![call("CONDITION_TRUE", vec![])],
            vec![call(
                "SET_TIMER",
                vec![parameter("SavedClock", 0), parameter("", 120)],
            )],
        );
        begin.flags |= 2 | 16;
        let mut expired = script(
            "SavedExpiry",
            vec![call("TIMER_EXPIRED", vec![parameter("SavedClock", 0)])],
            vec![call(
                "INCREMENT_COUNTER",
                vec![parameter("", 1), parameter("SavedRan", 0)],
            )],
        );
        expired.flags |= 2 | 16;
        game.configure_opponent(rules(vec![begin, expired]), 1, OpponentDifficulty::Hard)
            .unwrap();
        game
    };
    let mut original = setup();
    for _ in 0..37 {
        original.step();
    }
    assert!(
        original.opponents[1]
            .as_ref()
            .unwrap()
            .state
            .counters
            .contains_key("SavedClock")
    );
    let identity = persistence::identity(&original, [71; 32], [81; 32], [93; 32]).unwrap();
    let bytes = persistence::encode(&original, &identity).unwrap();
    let mut restored = persistence::restore(&bytes, setup(), &identity).unwrap();
    assert_eq!(bytes, persistence::encode(&restored, &identity).unwrap());
    for _ in 0..150 {
        original.step();
        restored.step();
        assert_eq!(
            persistence::digest(&original).unwrap(),
            persistence::digest(&restored).unwrap()
        );
    }
    assert!(
        restored.opponents[1]
            .as_ref()
            .unwrap()
            .state
            .counters
            .contains_key("SavedRan")
    );
}

#[test]
fn snapshot_ai_rules_are_external_and_cannot_be_replaced_by_a_saved_owner_graph() {
    use crate::skirmish::persistence;
    let baseline = || {
        let mut game = super::super::tests::game();
        let mut source = rules(Vec::new());
        source
            .build_facilities
            .push("ImmutableSourceBindingNotStoredInTheMutableSnapshot".into());
        game.configure_opponent(source, 1, OpponentDifficulty::Hard)
            .unwrap();
        game
    };
    let mut game = baseline();
    let identity = persistence::identity(&game, [1; 32], [2; 32], [3; 32]).unwrap();
    let bytes = persistence::encode(&game, &identity).unwrap();
    let marker = b"ImmutableSourceBindingNotStoredInTheMutableSnapshot";
    assert!(!bytes.windows(marker.len()).any(|part| part == marker));
    let restored = persistence::restore(&bytes, baseline(), &identity).unwrap();
    assert!(Arc::ptr_eq(
        &restored.opponents[1].as_ref().unwrap().rules,
        restored.opponent_rules.as_ref().unwrap()
    ));
    let mut replacement = rules(Vec::new());
    replacement
        .build_facilities
        .push("DifferentUnboundRule".into());
    game.opponents[1].as_mut().unwrap().rules = Arc::new(replacement);
    let tampered = persistence::encode(&game, &identity).unwrap();
    assert!(persistence::restore(&tampered, baseline(), &identity).is_err());
}

#[test]
fn snapshot_keeps_scriptless_dynamic_ai_production_teams_and_rejects_wrong_script_arrays() {
    use crate::skirmish::persistence;
    let baseline = || {
        let mut game = super::super::tests::game();
        let source = script("AuthoredScript", vec![], vec![]);
        game.configure_opponent(rules(vec![source]), 1, OpponentDifficulty::Easy)
            .unwrap();
        game
    };
    let mut game = baseline();
    // Both real collector production and bridge repair use this constructor:
    // no template, no script array, but a retained request/team identity.
    game.opponents[1]
        .as_mut()
        .unwrap()
        .state
        .teams
        .push(Team::new(None, game.tick, 0));
    let identity = persistence::identity(&game, [1; 32], [2; 32], [3; 32]).unwrap();
    let bytes = persistence::encode(&game, &identity).unwrap();
    let mut restored = persistence::restore(&bytes, baseline(), &identity).unwrap();
    for _ in 0..90 {
        game.step();
        restored.step();
        assert_eq!(
            persistence::digest(&game).unwrap(),
            persistence::digest(&restored).unwrap()
        );
    }
    let team = &mut game.opponents[1].as_mut().unwrap().state.teams[0];
    team.scripts.push(ScriptState {
        active: true,
        next: game.tick,
    });
    let malformed = persistence::encode(&game, &identity).unwrap();
    assert!(persistence::restore(&malformed, baseline(), &identity).is_err());
}
