//! Acquisition, guard and attack-move scenarios.
use super::*;

#[test]
fn idle_acquisition_excludes_unarmed_buildings_unless_enabled() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let center = game.type_for(1, Kind::CommandCenter).unwrap();
    let actor = game.spawn(tank, 0, [305.0, 505.0], true);
    let building = game.spawn(center, 1, [405.0, 505.0], true);
    for _ in 0..180 {
        game.step();
    }
    assert!(matches!(game.entities[actor].ai.order, Order::Idle));
    game.catalog[tank].ai.acquisition |= crate::skirmish::UnitAi::BUILDINGS;
    game.stop(actor).unwrap();
    game.step();
    assert!(matches!(game.entities[actor].ai.order, Order::Attack(id) if id == building));
}

#[test]
fn attack_move_fights_then_resumes_its_retained_destination() {
    let (mut game, actor) = crate::skirmish::ground_movement::tests::moving_tank();
    game.set_object_position(actor, [305.0, 505.0, 0.0]);
    let worker = game.type_for(1, Kind::Builder).unwrap();
    let target = game.spawn(worker, 1, [365.0, 505.0], true);
    game.attack_move(actor, [455.0, 505.0]).unwrap();
    for _ in 0..900 {
        game.step();
    }
    assert!(!game.entities[target].alive());
    // Native CloseEnoughDist=1 ends movement without snapping the world pose.
    assert!(distance_squared(game.entities[actor].position, [455.0, 505.0]) < 1.0);
    assert!(matches!(game.entities[actor].ai.order, Order::Idle));
}

#[test]
fn blocked_guard_center_stays_exact_while_only_the_return_goal_is_adjusted() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let actor = game.spawn(tank, 0, [305.0, 505.0], true);
    let center = [185.25, 305.125]; // Inside the original friendly command center.
    game.guard(actor, center).unwrap();
    assert!(
        matches!(game.entities[actor].ai.order, Order::Guard(point) if point.map(f32::to_bits) == center.map(f32::to_bits))
    );
    let returned = game.entities[actor].ai.guard.return_position;
    assert_ne!(
        [returned[0], returned[1]].map(f32::to_bits),
        center.map(f32::to_bits)
    );
    for _ in 0..60 {
        game.step();
    }
    assert!(
        matches!(game.entities[actor].ai.order, Order::Guard(point) if point.map(f32::to_bits) == center.map(f32::to_bits))
    );
}

#[test]
fn player_guard_edge_clipping_keeps_source_nearest_edge_and_corner_tie_order() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let actor = game.spawn(tank, 0, [305.0, 505.0], true);
    for (point, expected) in [
        ([-10.0, 300.0], [0.0, 300.0]),
        ([810.0, 300.0], [800.0, 300.0]),
        ([400.0, -10.0], [400.0, 0.0]),
        ([400.0, 610.0], [400.0, 600.0]),
        ([-10.0, -10.0], [-10.0, 0.0]),
        ([400.125, 599.75], [400.125, 599.75]),
    ] {
        game.guard(actor, point).unwrap();
        assert!(
            matches!(game.entities[actor].ai.order, Order::Guard(center) if center.map(f32::to_bits) == expected.map(f32::to_bits))
        );
    }
    assert!(game.guard(actor, [f32::NAN, 30.0]).is_err());
    assert!(game.guard(0, [30.0, 30.0]).is_err());
}

#[test]
fn point_guard_pursues_within_its_leash_then_returns_to_guard_center() {
    let mut game = ground_game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let worker = game.type_for(1, Kind::Builder).unwrap();
    game.ai_rules.guard_outer_human = 1.5;
    let actor = game.spawn(tank, 0, [305.0, 505.0], true);
    let target = game.spawn(worker, 1, [425.0, 505.0], true);
    game.guard(actor, [305.0, 505.0]).unwrap();
    for _ in 0..40 {
        game.step();
    }
    assert_eq!(game.entities[actor].ai.ai_target, Some(target));
    // Source guard tracks the same nemesis outside the inner range; after it
    // leaves the outer range the unit returns, preserving its guard order.
    game.set_object_position(target, [505.0, 505.0, 0.0]);
    game.update_ground_contacts();
    for _ in 0..40 {
        game.step();
    }
    assert!(game.entities[actor].position[0] > 305.0);
    game.set_object_position(target, [755.0, 505.0, 0.0]);
    game.update_ground_contacts();
    for _ in 0..300 {
        game.step();
    }
    assert!(matches!(game.entities[actor].ai.order, Order::Guard(_)));
    assert_ground_arrival(&game, actor, [305.0, 505.0]);
}

#[test]
fn guard_idle_damage_hook_uses_source_chase_deadline_before_next_scan() {
    let mut game = ground_game();
    game.ai_rules.guard_chase_frames = 7;
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let actor = game.spawn(tank, 0, [305.0, 505.0], true);
    game.guard(actor, [305.0, 505.0]).unwrap();
    for _ in 0..30 {
        game.step();
        if matches!(game.entities[actor].ai.guard.phase, ai::GuardPhase::Idle) {
            break;
        }
    }
    assert!(matches!(
        game.entities[actor].ai.guard.phase,
        ai::GuardPhase::Idle
    ));
    // Isolate the asynchronous damaged-by hook from the ordinary scan timer.
    game.entities[actor].ai.guard.next_scan = game.tick + 1000;
    let attacker = game.spawn(tank, 1, [405.0, 505.0], true);
    game.attack(attacker, actor).unwrap();
    for _ in 0..60 {
        game.step();
        if matches!(
            game.entities[actor].ai.guard.phase,
            ai::GuardPhase::Aggressor
        ) {
            break;
        }
    }
    assert!(game.entities[actor].health < game.catalog[tank].initial_health);
    assert!(matches!(
        game.entities[actor].ai.guard.phase,
        ai::GuardPhase::Aggressor
    ));
    assert_eq!(game.entities[actor].ai.ai_target, Some(attacker));
    assert_eq!(game.entities[actor].ai.guard.deadline, game.tick + 7);
    assert!(game.entities[actor].ai.guard.next_scan < game.tick + 1000);
}

#[test]
fn unarmed_member_accepts_attack_move_without_acquiring_or_firing() {
    let (mut game, tank) = crate::skirmish::ground_movement::tests::moving_tank();
    let ground = game.catalog[game.entities[tank].type_index]
        .locomotor
        .ground
        .take();
    let worker = game.type_for(0, Kind::Builder).unwrap();
    game.catalog[worker].locomotor.ground = ground;
    let actor = game.spawn(worker, 0, [305.0, 505.0], true);
    let enemy = game.spawn(worker, 1, [365.0, 505.0], true);
    game.attack_move(actor, [455.0, 505.0]).unwrap();
    for _ in 0..240 {
        game.step();
    }
    // Native CloseEnoughDist=1 ends movement without snapping the world pose.
    assert!(distance_squared(game.entities[actor].position, [455.0, 505.0]) < 1.0);
    assert!(
        (game.entities[enemy].health - game.catalog[worker].initial_health).abs() < f32::EPSILON
    );
}

#[test]
fn guard_return_route_failure_retains_guard_and_enters_inner_scan_state() {
    let mut game = ground_game();
    game.clear_match_state();
    game.rebuild_navigation();
    game.initialize_map_side_players().unwrap();
    game.grid = Grid::new(200, 200, []).unwrap();
    game.navigation = game.grid.clone();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    game.catalog[tank].geometry.major = 25.0;
    game.catalog[tank].geometry.minor = 25.0;
    // A barrier can yield a successful closest path. Fill the native path-info
    // pool with disjoint five-cell-wide footprints to force an actual failure.
    for y in 0..30_u16 {
        for x in 0..40_u16 {
            game.spawn(
                tank,
                0,
                [f32::from(25 + 50 * x), f32::from(25 + 50 * y)],
                true,
            );
        }
    }
    game.refresh_occupancy();
    assert_eq!(game.route_units(0).info_available, 0);
    let goal = [1905.0, 1805.0];
    game.guard(0, goal).unwrap();
    game.process_path_service();
    assert!(game.entities[0].ai.path_request.failed);
    game.update_order(0);
    assert!(matches!(game.entities[0].ai.order, Order::Guard(_)));
    assert!(matches!(
        game.entities[0].ai.guard.phase,
        ai::GuardPhase::Inner
    ));
    assert_eq!(
        game.entities[0].position.map(f32::to_bits),
        [25.0_f32, 25.0].map(f32::to_bits)
    );
}
