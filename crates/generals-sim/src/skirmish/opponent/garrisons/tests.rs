use super::*;
use crate::skirmish::{
    Kind, OpponentDifficulty, Order,
    containment::{Art, GarrisonRules, PassengerWeapons, Rules},
    opponent::{AiArea, AiParameter, Team, teams},
    tests::fixture_type,
    visibility::{Status, VisibilityRules},
};

pub(in crate::skirmish::opponent) fn fixture() -> (Skirmish, OpponentRules, State, usize) {
    host_fixture("GarrisonContain")
}

fn host_fixture(family: &str) -> (Skirmish, OpponentRules, State, usize) {
    let mut game = crate::skirmish::tests::game();
    let mut unit = fixture_type(game.players[1].faction, Kind::Barracks);
    unit.name = "ChinaBunker".into();
    unit.kind_of = vec!["STRUCTURE".into()];
    unit.geometry.major = 12.0;
    unit.geometry.minor = 12.0;
    unit.contain = Some(Rules {
        cave_index: None,
        payload: None,
        payload_templates: Vec::new(),
        experience_sink_for_rider: true,
        passengers_in_turret: false,
        orient_like_container_on_exit: false,
        assault_heal_ratio: None,
        heal: None,
        tunnel: None,
        garrison: (family == "GarrisonContain").then_some(GarrisonRules {
            allow_enemies: false,
            allow_neutral: true,
            immune_to_clear: false,
            heal_frames: None,
            stations: None,
        }),
        capacity: 2,
        allowed: vec!["INFANTRY".into()],
        forbidden: vec![],
        weapons: PassengerWeapons {
            pass_bonuses: false,
            fire: false,
            upgrade_transport: false,
        },
        relationships: crate::skirmish::containment::Relationships {
            allies: true,
            enemies: false,
            neutral: true,
        },
        exit_flags: 0,
        exit_frames: 0,
        door_frames: 0,
        exit_paths: 0,
        regen_percent: 0.0,
        death: crate::skirmish::containment::RiderDeath {
            damage: 0.0,
            burned: false,
            destroy_if_not_free: false,
        },
        damage_thresholds: [0.5, 0.1],
        art: std::array::from_fn(|_| Art {
            exits: vec![],
            fire_points: crate::skirmish::containment::tests::fire_points(&[[0.0, 0.0, 10.0]]),
        }),
    });
    crate::skirmish::tests::register_update(&mut unit, family);
    let kind = game.catalog.len();
    game.catalog.push(unit);
    let rules = super::super::tests::rules(vec![]);
    let mut state = State::new(&mut game, &rules, 1, OpponentDifficulty::Hard, 0);
    state.teams.push(Team::new(None, 0, 0));
    (game, rules, state, kind)
}

fn bind_members(game: &mut Skirmish, state: &mut State, members: Vec<usize>) {
    let prototype = game
        .team_membership
        .add_prototype(state.owner, "Garrison recipe".into());
    let native = game.team_membership.create_team(prototype);
    state.teams[0].native_instance = Some(native);
    for &id in members.iter().rev() {
        game.team_membership.set_team(id, Some(native));
    }
    state.teams[0].members = members;
    game.team_membership.activate(native);
}

#[test]
fn hacker_uses_kind_only_center_filter_then_enter_rejects_foreign_ownership() {
    let (mut game, rules, mut state, kind) = host_fixture("InternetHackContain");
    game.catalog[kind].kind_of.push("FS_INTERNET_CENTER".into());
    let foreign = game.spawn(kind, 0, [400.0, 300.0], true);
    let own = game.spawn(kind, 1, [650.0, 300.0], true);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    game.catalog[infantry].kind_of.push("MONEY_HACKER".into());
    let hacker = game.spawn(infantry, 1, [300.0, 300.0], true);
    bind_members(&mut game, &mut state, vec![hacker]);
    game.update_ground_contacts();
    let command = call("TEAM_GARRISON_NEAREST_BUILDING", &["<This Team>"]);
    assert!(teams::action(&mut game, &rules, &mut state, &command, Some(0)).is_some());
    // privateEnter tests admission before clearing the previous order. The
    // kind-only assignment to the nearer foreign center therefore consumes
    // the hacker without sending it to the farther friendly center.
    assert!(!game.can_enter(hacker, foreign));
    assert!(game.can_enter(hacker, own));
    assert!(matches!(game.entities[hacker].ai.order, Order::Idle));
    assert!(game.entities[own].containment.waiting.is_empty());
    game.step();
    assert!(game.entities[hacker].contained_by().is_none());
    assert!(!matches!(game.entities[hacker].ai.order, Order::Enter(host) if host == own));
    assert!(game.passengers(own).is_empty());
}

fn call(name: &str, arguments: &[&str]) -> AiCall {
    AiCall {
        name: name.into(),
        parameters: arguments
            .iter()
            .map(|text| AiParameter {
                text: (*text).into(),
                integer: 0,
                real: 0.0,
                position: None,
            })
            .collect(),
    }
}

#[test]
fn assignment_spreads_infantry_by_occupant_count_and_skips_armed_vehicles() {
    let (mut game, rules, mut state, kind) = fixture();
    let first = game.spawn(kind, 1, [400.0, 300.0], true);
    let second = game.spawn(kind, game.neutral_owner(), [650.0, 300.0], true);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    game.catalog[infantry].transport_slots = 9;
    let vehicle = game.type_for(1, Kind::Tank).unwrap();
    let tank = game.spawn(vehicle, 1, [300.0, 200.0], true);
    let riders = (0..3)
        .map(|_| game.spawn(infantry, 1, [300.0, 300.0], true))
        .collect::<Vec<_>>();
    bind_members(
        &mut game,
        &mut state,
        vec![riders[0], tank, riders[1], riders[2]],
    );
    game.update_ground_contacts();
    let call = call("TEAM_GARRISON_NEAREST_BUILDING", &["<This Team>"]);
    assert!(teams::action(&mut game, &rules, &mut state, &call, Some(0)).is_some());
    assert!(matches!(game.entities[riders[0]].ai.order, Order::Enter(host) if host == first));
    assert!(matches!(game.entities[riders[1]].ai.order, Order::Enter(host) if host == first));
    assert!(matches!(game.entities[riders[2]].ai.order, Order::Enter(host) if host == second));
    assert!(matches!(game.entities[tank].ai.order, Order::Idle));
}

#[test]
fn approach_uses_first_member_and_polygon_not_team_centroid_or_owner() {
    let (mut game, mut rules, mut state, kind) = fixture();
    let close = game.spawn(kind, 0, [400.0, 300.0], true);
    let far = game.spawn(kind, 1, [650.0, 300.0], true);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    let leader = game.spawn(infantry, 1, [300.0, 300.0], true);
    let tail = game.spawn(infantry, 1, [700.0, 300.0], true);
    bind_members(&mut game, &mut state, vec![leader, tail]);
    // Work-order accounting appends; native membership prepends.
    state.teams[0].members.reverse();
    rules.map.areas.push(AiArea {
        name: "Perimeter".into(),
        points: vec![
            [250.0, 200.0],
            [750.0, 200.0],
            [750.0, 400.0],
            [250.0, 400.0],
        ],
    });
    game.update_ground_contacts();
    assert_eq!(
        nearest_type(
            &game,
            game.entities[leader].position,
            "ChinaBunker",
            &rules.map.areas[0],
            false
        ),
        Some(close)
    );
    let order = call(
        "TEAM_MOVE_TOWARDS_NEAREST_OBJECT_TYPE",
        &["<This Team>", "ChinaBunker", "Perimeter"],
    );
    assert!(teams::action(&mut game, &rules, &mut state, &order, Some(0)).is_some());
    for id in [leader, tail] {
        assert_eq!(game.entities[id].ai.command.goal_object, Some(close));
        assert_eq!(
            game.entities[id].ai.command.last_command_source,
            crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT
        );
        let Order::Move(goal) = game.entities[id].ai.order else {
            panic!("member did not receive source move")
        };
        assert!(
            distance_squared(goal, game.entities[close].position)
                < distance_squared(goal, game.entities[far].position)
        );
    }
    // Native canPlayerGarrison rejects an enemy, even though the approach action
    // deliberately has no relationship filter.
    assert!(!garrisonable(&game, 1, close));
}

#[test]
fn native_nearest_type_filter_accepts_a_reskinned_building() {
    let (mut game, _, _, kind) = fixture();
    let mut unit = fixture_type(game.players[1].faction, Kind::Barracks);
    unit.name = "BunkerReskin".into();
    unit.reskin = Some("ChinaBunker".into());
    let variant = game.catalog.len();
    game.catalog.push(unit);
    let closest = game.spawn(variant, 0, [400.0, 300.0], true);
    game.spawn(kind, 1, [650.0, 300.0], true);
    let area = AiArea {
        name: "Perimeter".into(),
        points: vec![
            [250.0, 200.0],
            [750.0, 200.0],
            [750.0, 400.0],
            [250.0, 400.0],
        ],
    };
    game.update_ground_contacts();
    assert_eq!(
        nearest_type(&game, [300.0, 300.0], "ChinaBunker", &area, false),
        Some(closest)
    );
}

#[test]
fn contained_garrison_occupant_keeps_looking_but_transport_occupant_does_not() {
    let (mut game, _, _, kind) = fixture();
    for unit in &mut game.catalog {
        unit.sight.clearing_range = 0.0;
    }
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    game.catalog[infantry].sight.clearing_range = 120.0;
    let host = game.spawn(kind, 1, [400.0, 300.0], true);
    let rider = game.spawn(infantry, 1, [400.0, 300.0], true);
    game.add_to_contain(rider, host);
    game.configure_visibility(VisibilityRules {
        enable_player_observer: false,
        cell_size: 40.0,
        unlook_persist_frames: 0,
        use_shroud: true,
    })
    .unwrap();
    game.update_visibility();
    assert!(game.entities[rider].masked());
    assert!(matches!(
        game.visibility_cell(1, [440.0, 300.0]),
        Status::Clear
    ));
    let mut transport = fixture_type(game.players[1].faction, Kind::Vehicle);
    transport.contain = Some(crate::skirmish::containment::tests::rules(0.0, 0.0));
    transport.sight.clearing_range = 0.0;
    crate::skirmish::tests::register_update(&mut transport, "TransportContain");
    let transport_type = game.catalog.len();
    game.catalog.push(transport);
    let carrier = game.spawn(transport_type, 1, [400.0, 300.0], true);
    game.remove_passenger(rider, host);
    game.add_to_contain(rider, carrier);
    assert_eq!(game.entities[rider].contained_by(), Some(carrier));
    game.tick += 1;
    game.update_visibility();
    assert!(matches!(
        game.visibility_cell(1, [440.0, 300.0]),
        Status::Fogged
    ));
    game.remove_passenger(rider, carrier);
    assert!(matches!(
        game.visibility_cell(1, [440.0, 300.0]),
        Status::Clear
    ));
}

#[test]
fn rejected_damaged_host_consumes_assignment_and_preserves_previous_guard() {
    let (mut game, _, mut state, kind) = fixture();
    let host = game.spawn(kind, 1, [400.0, 300.0], true);
    game.change_body_health(host, -game.entities[host].max_health * 0.95);
    game.spawn(kind, 1, [600.0, 300.0], true);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    let rider = game.spawn(infantry, 1, [300.0, 300.0], true);
    game.set_order(rider, Order::Guard([300.0, 300.0]));
    bind_members(&mut game, &mut state, vec![rider]);
    game.update_ground_contacts();
    assert!(!game.can_enter(rider, host));
    assert!(assign(&mut game, &state, 0).is_some());
    assert!(matches!(game.entities[rider].ai.order, Order::Guard(_)));
    assert!(game.entities[host].containment.waiting.is_empty());
}

#[test]
fn stationary_goal_loss_keeps_the_last_native_move_destination() {
    let (mut game, mut rules, mut state, kind) = fixture();
    let host = game.spawn(kind, 1, [400.0, 300.0], true);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    let rider = game.spawn(infantry, 1, [300.0, 300.0], true);
    bind_members(&mut game, &mut state, vec![rider]);
    rules.map.areas.push(AiArea {
        name: "Perimeter".into(),
        points: vec![
            [250.0, 200.0],
            [750.0, 200.0],
            [750.0, 400.0],
            [250.0, 400.0],
        ],
    });
    game.update_ground_contacts();
    approach(&mut game, &rules, &state, 0, "ChinaBunker", "Perimeter").unwrap();
    let Order::Move(goal) = game.entities[rider].ai.order else {
        panic!("no source approach")
    };
    game.entities[host].owner = 0;
    game.entities[host].health = 0.0;
    game.rebuild_navigation();
    game.update_order(rider);
    assert!(
        matches!(game.entities[rider].ai.order, Order::Move(point) if point.map(f32::to_bits) == goal.map(f32::to_bits))
    );
}

#[test]
fn native_move_then_garrison_sequence_reaches_blocked_structure_and_boards() {
    let (mut game, mut rules, mut state, kind) = fixture();
    let host = game.spawn(kind, 1, [400.0, 300.0], true);
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    game.catalog[infantry].locomotor.ground =
        Some(crate::skirmish::ground_movement::tests::ground_rules(
            crate::skirmish::locomotor::GroundAppearance::Legs,
        ));
    let rider = game.spawn(infantry, 1, [300.0, 300.0], true);
    bind_members(&mut game, &mut state, vec![rider]);
    state.enabled = 0;
    rules.map.areas.push(AiArea {
        name: "Perimeter".into(),
        points: vec![
            [250.0, 200.0],
            [750.0, 200.0],
            [750.0, 400.0],
            [250.0, 400.0],
        ],
    });
    rules.factions[0]
        .scripts
        .push(crate::skirmish::opponent::AiScript {
            name: "Garrison orders".into(),
            group: None,
            flags: 32 | 5,
            delay_frames: 0,
            conditions: Vec::new(),
            actions: vec![
                call(
                    "TEAM_MOVE_TOWARDS_NEAREST_OBJECT_TYPE",
                    &["<This Team>", "ChinaBunker", "Perimeter"],
                ),
                call("TEAM_GARRISON_NEAREST_BUILDING", &["<This Team>"]),
            ],
            false_actions: Vec::new(),
        });
    game.rebuild_navigation();
    game.update_ground_contacts();
    let sequence = call(
        "TEAM_EXECUTE_SEQUENTIAL_SCRIPT",
        &["<This Team>", "Garrison orders"],
    );
    assert!(teams::action(&mut game, &rules, &mut state, &sequence, Some(0)).is_some());
    game.opponents[1] = Some(crate::skirmish::opponent::Opponent {
        rules: std::sync::Arc::new(rules),
        state,
    });
    game.progress_opponent_sequences();
    assert_eq!(game.entities[rider].ai.command.goal_object, Some(host));
    assert_eq!(
        game.entities[rider].ai.command.last_command_source,
        crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT
    );
    assert_eq!(
        game.entities[rider].ai.locomotor_set,
        crate::skirmish::locomotor::set::NORMAL
    );
    assert!(game.entities[rider].contained_by().is_none());
    for _ in 0..1200 {
        game.step();
        if game.entities[rider].contained_by().is_some() {
            break;
        }
    }
    assert_eq!(game.entities[rider].contained_by(), Some(host));
    assert_eq!(game.passengers(host), vec![rider]);
    assert!(
        game.opponents[1]
            .as_ref()
            .unwrap()
            .state
            .unsupported
            .is_empty()
    );
}

#[test]
fn scripted_exit_uses_current_native_members_and_preserves_departed_units() {
    for command in ["TEAM_EXIT_ALL", "TEAM_EXIT_ALL_BUILDINGS"] {
        let (mut game, rules, mut state, kind) = fixture();
        let first = game.spawn(kind, 1, [400.0, 300.0], true);
        let second = game.spawn(kind, 1, [650.0, 300.0], true);
        let infantry = game.type_for(1, Kind::Infantry).unwrap();
        let rider = game.spawn(infantry, 1, [400.0, 300.0], true);
        let departed = game.spawn(infantry, 1, [650.0, 300.0], true);
        game.add_to_contain(rider, first);
        game.add_to_contain(departed, second);
        assert_eq!(game.entities[rider].contained_by(), Some(first));
        assert_eq!(game.entities[departed].contained_by(), Some(second));
        let members = if command == "TEAM_EXIT_ALL" {
            vec![first, second]
        } else {
            vec![rider, departed]
        };
        bind_members(&mut game, &mut state, members.clone());
        let default = game.team_membership.default_team(1);
        game.team_membership.set_team(members[1], Some(default));
        assert_eq!(state.teams[0].members.len(), 2);
        assert!(
            action(
                &mut game,
                &rules,
                &state,
                &call(command, &["<This Team>"]),
                0
            )
            .is_some()
        );
        assert!(matches!(
            game.entities[rider].ai.order,
            Order::ExitContainer
        ));
        assert_eq!(
            game.entities[rider].ai.command.last_command_source,
            crate::skirmish::ai_goals::COMMAND_FROM_SCRIPT
        );
        assert!(!matches!(
            game.entities[departed].ai.order,
            Order::ExitContainer
        ));
        for _ in 0..120 {
            game.step();
            if game.entities[rider].contained_by().is_none() {
                break;
            }
        }
        assert!(game.entities[rider].contained_by().is_none());
        assert_eq!(game.entities[departed].contained_by(), Some(second));
    }
}

#[test]
fn garrison_filter_uses_player_to_target_relation_and_effective_death() {
    let (mut game, _, _, kind) = fixture();
    game.layout
        .map_sides
        .push(crate::skirmish::map_scripts::SideDefinition {
            color: None,
            name: "CivilianHost".into(),
            faction: "FactionCivilian".into(),
            human: false,
            gatherers: [0; 3],
            template_money: 0,
            start_money: 0,
            allies: Vec::new(),
            enemies: vec!["player1".into()],
        });
    game.reset_slots(game.slots.clone()).unwrap();
    let owner = game.placed_map_team("teamCivilianHost").0;
    let host = game.spawn(kind, owner, [400.0, 300.0], true);
    assert!(game.enemies(owner, 1));
    assert!(!game.enemies(1, owner));
    assert!(!game.allied(1, owner));
    assert!(garrisonable(&game, 1, host));
    game.entities[host].health = 0.0;
    assert!(!game.entities[host].is_effectively_dead());
    assert!(garrisonable(&game, 1, host));
    game.entities[host].set_effectively_dead(true);
    assert!(!garrisonable(&game, 1, host));
}
