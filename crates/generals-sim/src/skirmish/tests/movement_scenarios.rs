//! Locomotion, goal claims, formations and waypoint scenarios.
use super::*;

#[test]
fn movement_rejects_invalid_points_and_turns_before_advancing() {
    let mut game = game();
    for destination in [[f32::NAN, 0.0], [f32::INFINITY, 10.0]] {
        assert!(game.move_to(1, destination).is_err());
    }
    // Pathfinder clips a finite out-of-map request to a legal edge cell.
    for edge in [[-1.0, 0.0], [1000.0, 10.0]] {
        game.move_to(1, edge).unwrap();
        assert!(
            matches!(game.entities[1].ai.order, Order::Move(goal) if game.cell_at(goal).is_some())
        );
    }
    let start = game.entities[1].position;
    game.set_object_orientation(1, 0.0);
    game.move_to(1, [start[0] - 30.0, start[1]]).unwrap();
    game.step();
    assert!(distance_squared(game.entities[1].position, start) < f32::EPSILON);
    assert!(game.entities[1].facing.abs() > 0.0);
    for _ in 0..90 {
        game.step();
    }
    assert!(game.entities[1].position[0] < start[0] - 20.0);
}

#[test]
fn native_goal_claims_adjust_later_allies_without_moving_the_first_goal() {
    let mut game = game();
    let first = game.spawn(1, 0, [105.0, 105.0], true);
    let second = game.spawn(1, 0, [105.0, 125.0], true);
    let requested = [345.25, 105.75];
    game.materialize_selection_group(0, &[first]);
    game.move_to(first, requested).unwrap();
    game.materialize_selection_group(0, &[second]);
    game.move_to(second, requested).unwrap();
    let Order::Move(second_goal) = game.entities[second].ai.order else {
        panic!("Second move was not accepted")
    };
    assert!(distance_squared(second_goal, [355.0, 105.0]) < 0.001);
    let Order::Move(first_goal) = game.entities[first].ai.order else {
        panic!("First move was replaced")
    };
    assert!(distance_squared(first_goal, requested) < 0.001);
    for _ in 0..350 {
        game.step();
    }
    assert!(distance_squared(game.entities[first].position, requested) < 0.001);
    assert!(distance_squared(game.entities[second].position, second_goal) < 0.001);
    assert!(
        distance_squared(
            game.entities[first].position,
            game.entities[second].position
        ) > 90.0
    );
}

#[test]
fn goal_claims_cover_the_native_even_diameter_body_and_release_on_death() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    game.catalog[tank].geometry.major = 12.0;
    game.catalog[tank].ai.acquisition &= !crate::skirmish::UnitAi::IDLE;
    let large = game.spawn(tank, 0, [305.0, 105.0], true);
    let small = game.spawn(1, 0, [305.0, 145.0], true);
    let requested = [445.0, 105.0];
    game.move_to(large, requested).unwrap();
    game.move_to(small, requested).unwrap();
    let Order::Move(goal) = game.entities[small].ai.order else {
        panic!("Small unit has no move")
    };
    assert!(distance_squared(goal, [435.0, 115.0]) < 0.001);
    let large_cells = game.body_cells(large, game.movement_cell(large, requested).unwrap());
    assert!(!large_cells.contains(&game.movement_cell(small, goal).unwrap()));
    game.entities[large].health = 0.0;
    game.move_to(small, requested).unwrap();
    let Order::Move(goal) = game.entities[small].ai.order else {
        panic!("Released goal was rejected")
    };
    assert!(distance_squared(goal, requested) < 0.001);
}

#[test]
fn infantry_group_uses_native_columns_and_arrives_at_distinct_claimed_goals() {
    let mut game = ground_game();
    game.ai_rules.distance_requires_group = 500.0;
    let infantry = game.type_for(0, Kind::Infantry).unwrap();
    game.catalog[infantry].ai.acquisition &= !crate::skirmish::UnitAi::IDLE;
    let mut members = Vec::new();
    for x in [245.0, 265.0] {
        for y in [435.0, 455.0, 475.0] {
            members.push(game.spawn(infantry, 0, [x, y], true));
        }
    }
    game.group_move_to(&members, [665.0, 455.0], false).unwrap();
    let goals: Vec<_> = members
        .iter()
        .map(|&id| {
            assert!(matches!(game.entities[id].ai.order, Order::FollowPath));
            {
                let point = game.entities[id].ai.waypoints.points.last().unwrap();
                [point[0], point[1]]
            }
        })
        .collect();
    for (index, &goal) in goals.iter().enumerate() {
        assert!(
            goals[..index]
                .iter()
                .all(|&other| distance_squared(goal, other) >= 99.0)
        );
    }
    for _ in 0..750 {
        game.step();
    }
    for (&id, goal) in members.iter().zip(goals) {
        assert_ground_arrival(&game, id, goal);
        assert!(matches!(game.entities[id].ai.order, Order::Idle));
    }
}

#[test]
fn mixed_group_keeps_group_snapping_after_infantry_columns_take_the_other_members() {
    let mut game = game();
    game.ai_rules.distance_requires_group = 500.0;
    let infantry = game.type_for(0, Kind::Infantry).unwrap();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let mut members: Vec<_> = [435.0, 455.0, 475.0]
        .into_iter()
        .map(|y| game.spawn(infantry, 0, [245.0, y], true))
        .collect();
    let vehicle = game.spawn(tank, 0, [265.0, 455.0], true);
    members.push(vehicle);
    let clicked = [665.25, 455.75];
    game.group_move_to(&members, clicked, false).unwrap();
    assert!(
        members[..3]
            .iter()
            .all(|&id| matches!(game.entities[id].ai.order, Order::FollowPath))
    );
    let Order::Move(goal) = game.entities[vehicle].ai.order else {
        panic!("The lone remaining vehicle needs the individual group branch")
    };
    // AIPathfind uses the complete group's count, so the lone remaining
    // vehicle must not receive the single-selection exact-click exception.
    assert!((goal[0].rem_euclid(CELL_SIZE) - 5.0).abs() < 0.001);
    assert!((goal[1].rem_euclid(CELL_SIZE) - 5.0).abs() < 0.001);
    assert!(distance_squared(goal, clicked) > 0.1);
}

#[test]
fn gathering_preserves_native_nearest_first_claims_instead_of_stacking() {
    let mut game = game();
    let members: Vec<_> = [[305.0, 405.0], [325.0, 405.0], [315.0, 425.0]]
        .into_iter()
        .map(|point| game.spawn(1, 0, point, true))
        .collect();
    game.group_move_to(&members, [315.0, 410.0], false).unwrap();
    let goals: Vec<_> = members
        .iter()
        .map(|&id| {
            let Order::Move(goal) = game.entities[id].ai.order else {
                panic!("Gather must use movement")
            };
            goal
        })
        .collect();
    for (index, &goal) in goals.iter().enumerate() {
        assert!(
            goals[..index]
                .iter()
                .all(|&other| distance_squared(goal, other) >= 99.0)
        );
    }
    for _ in 0..120 {
        game.step();
    }
    for (&id, goal) in members.iter().zip(goals) {
        assert!(distance_squared(game.entities[id].position, goal) < 0.001);
    }
}

#[test]
fn alt_appending_to_an_active_move_preserves_the_first_destination() {
    let mut game = ground_game();
    let unit = game.spawn(1, 0, [105.0, 105.0], true);
    let first = [305.25, 105.75];
    let second = [305.5, 205.5];
    game.materialize_selection_group(0, &[unit]);
    game.move_to(unit, first).unwrap();
    game.queue_move_to(unit, second).unwrap();
    assert_eq!(game.entities[unit].ai.waypoints.points.len(), 2);
    assert!(
        distance_squared(
            [
                game.entities[unit].ai.waypoints.points[0][0],
                game.entities[unit].ai.waypoints.points[0][1]
            ],
            first
        ) < 0.001
    );
    assert!(
        distance_squared(
            [
                game.entities[unit].ai.waypoints.points[1][0],
                game.entities[unit].ai.waypoints.points[1][1]
            ],
            second
        ) < 0.001
    );
    for _ in 0..350 {
        game.step();
    }
    assert!(matches!(game.entities[unit].ai.order, Order::Idle));
    let goal = game.path_position(unit, game.movement_cell(unit, second).unwrap());
    assert_ground_arrival(&game, unit, goal);
}

#[test]
fn intermediate_waypoint_does_not_usurp_another_units_final_goal() {
    let (mut game, mover) = crate::skirmish::ground_movement::tests::moving_tank();
    game.set_object_position(mover, [105.0, 105.0, 0.0]);
    let tank = game.entities[mover].type_index;
    let other = game.spawn(tank, 0, [305.0, 85.0], true);
    let corner = [305.0, 105.0];
    let final_goal = [305.0, 205.0];
    let node = crate::grid::LayerCell {
        cell: game.movement_cell(other, corner).unwrap(),
        layer: game.entities[other].layer,
    };
    // The other unit must own the corner before the first waypoint is issued.
    game.move_to(other, corner).unwrap();
    assert!(!game.destination_unclaimed_on(mover, node));
    assert!(game.destination_unclaimed_on(other, node));
    game.queue_move_to(mover, corner).unwrap();
    game.queue_move_to(mover, final_goal).unwrap();
    game.step();
    assert!(!game.destination_unclaimed_on(mover, node));
    assert!(game.destination_unclaimed_on(other, node));
    let (points, index) = game.entities[mover].waypoint_path().unwrap();
    assert_eq!(index, 0);
    assert_eq!(
        points[0].map(f32::to_bits),
        [corner[0], corner[1], 0.0].map(f32::to_bits)
    );
    let mut advanced = false;
    for _ in 0..900 {
        game.step();
        advanced |= game.entities[mover]
            .waypoint_path()
            .is_some_and(|(_, index)| index == 1);
        if matches!(game.entities[mover].ai.order, Order::Idle)
            && matches!(game.entities[other].ai.order, Order::Idle)
        {
            break;
        }
    }
    assert!(advanced);
    assert!(matches!(game.entities[mover].ai.order, Order::Idle));
    assert!(matches!(game.entities[other].ai.order, Order::Idle));
    let close = game.catalog[tank]
        .locomotor
        .ground
        .as_ref()
        .unwrap()
        .close_enough;
    assert!(distance_squared(game.entities[mover].position, final_goal) < close * close);
    assert!(distance_squared(game.entities[other].position, corner) < close * close);
}

#[test]
fn approach_uses_a_reachable_cell_when_nearest_candidate_is_isolated() {
    let mut game = game();
    let isolated = Cell { x: 18, y: 20 };
    game.navigation = Grid::new(
        80,
        60,
        [
            Cell { x: 17, y: 20 },
            Cell { x: 19, y: 20 },
            Cell { x: 18, y: 19 },
            Cell { x: 18, y: 21 },
        ],
    )
    .unwrap();
    let from = [165.0, 205.0];
    let target = [205.0, 205.0];
    assert!(
        game.navigation
            .path(Cell { x: 16, y: 20 }, isolated)
            .is_none()
    );
    let path = game.approach_path(1, from, target, 20.0).unwrap().optimized;
    assert!(path.back().map(|node| node.cell) != Some(isolated));
    assert!(
        path.iter()
            .all(|&cell| !game.navigation.is_blocked(cell.cell))
    );
    assert!(distance_squared(cell_center(path.back().unwrap().cell), target) <= 400.0);
}

#[test]
fn optimized_move_travels_directly_without_grid_center_turns() {
    let mut game = game();
    let unit = game.spawn(1, 0, [105.0, 105.0], true);
    game.entities[unit].facing = 0.6_f32.atan2(0.8);
    let destination = [425.25, 345.1875];
    game.materialize_selection_group(0, &[unit]);
    game.move_to(unit, destination).unwrap();
    for _ in 0..60 {
        game.step();
    }
    let position = game.entities[unit].position;
    assert!((position[0] - 153.0).abs() < 0.001);
    assert!((position[1] - 141.0).abs() < 0.001);
    for _ in 0..400 {
        game.step();
    }
    assert!(distance_squared(game.entities[unit].position, destination) < 0.001);
    assert!(matches!(game.entities[unit].ai.order, Order::Idle));
}

#[test]
fn air_locomotor_crosses_a_ground_wall_that_blocks_ground_orders() {
    let mut game = game();
    game.navigation = Grid::new(80, 60, (0..60).map(|y| Cell { x: 40, y })).unwrap();
    let unit = game.spawn(1, 0, [205.0, 105.0], true);
    let destination = [605.0, 105.0];
    assert!(game.move_to(unit, destination).is_err());
    game.catalog[1].movement_surface = MovementSurface::Air;
    game.move_to(unit, destination).unwrap();
    for _ in 0..410 {
        game.step();
    }
    assert!(distance_squared(game.entities[unit].position, destination) < 0.001);
}

#[test]
fn exact_docking_segment_retains_order_and_reaches_subcell_coordinate() {
    let mut game = game();
    let unit = game.spawn(1, 0, [105.0, 105.0], true);
    game.entities[unit].ai.order = Order::Harvest(0);
    let destination = [109.25, 108.5];
    let mut arrived = false;
    for _ in 0..60 {
        if game.travel_to_exact(unit, destination) {
            arrived = true;
            break;
        }
    }
    assert!(arrived);
    assert!(distance_squared(game.entities[unit].position, destination) < 0.001);
    assert!(matches!(game.entities[unit].ai.order, Order::Harvest(0)));
}

#[test]
fn flying_dock_probe_ignores_only_the_actual_dock_object() {
    let mut game = game();
    game.catalog[1].movement_surface = MovementSurface::Air;
    game.catalog[1].locomotor.legal_surfaces = 8;
    let unit = game.spawn(1, 0, [105.0, 105.0], true);
    let dock_id = game.supplies[0].object;
    let dock = game.object_footprint(dock_id);
    let center = [dock.position[0], dock.position[1], 0.0];
    game.update_ground_contacts();
    assert_eq!(
        game.find_native_dock_position(unit, dock_id, center)
            .map(f32::to_bits),
        center.map(f32::to_bits)
    );

    fixture_warehouse(&mut game, dock.position, dock.major, 400, false);
    game.update_ground_contacts();
    let [x, y, _] = game.find_native_dock_position(unit, dock_id, center);
    assert!(
        distance_squared([x, y], dock.position) > (dock.major + 5.0).powi(2),
        "colocated second warehouse must block the flyer at {x}, {y}"
    );
}

#[test]
fn waypoints_preserve_requested_goals_advance_and_cancel_on_normal_orders() {
    let (mut game, actor) = crate::skirmish::ground_movement::tests::moving_tank();
    game.set_object_position(actor, [305.0, 405.0, 0.0]);
    let first = [405.0, 405.0];
    let second = [405.0, 505.0];
    game.queue_move_to(actor, first).unwrap();
    game.queue_move_to(actor, second).unwrap();
    let requested = [[first[0], first[1], 0.0], [second[0], second[1], 0.0]];
    let (points, index) = game.entities[actor].waypoint_path().unwrap();
    assert_eq!(index, 0);
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].map(f32::to_bits), requested[0].map(f32::to_bits));
    assert_eq!(points[1].map(f32::to_bits), requested[1].map(f32::to_bits));
    for _ in 0..900 {
        game.step();
        if game.entities[actor]
            .waypoint_path()
            .is_some_and(|(_, index)| index == 1)
        {
            break;
        }
    }
    let (points, index) = game.entities[actor].waypoint_path().unwrap();
    assert_eq!(index, 1);
    assert_eq!(
        points[index].map(f32::to_bits),
        requested[1].map(f32::to_bits)
    );
    assert_eq!(
        game.entities[actor]
            .ai
            .command
            .move_to
            .position
            .map(f32::to_bits),
        requested[1].map(f32::to_bits)
    );
    for _ in 0..900 {
        game.step();
        if game.entities[actor].waypoint_path().is_none() {
            break;
        }
    }
    assert!(matches!(game.entities[actor].ai.order, Order::Idle));
    let unit = &game.catalog[game.entities[actor].type_index];
    let close = unit.locomotor.ground.as_ref().unwrap().close_enough;
    assert!(distance_squared(game.entities[actor].position, second) < close * close);
    game.queue_move_to(actor, first).unwrap();
    game.move_to(actor, [505.0, 505.0]).unwrap();
    assert!(game.entities[actor].waypoint_path().is_none());
    game.queue_move_to(actor, first).unwrap();
    game.stop(actor).unwrap();
    assert!(game.entities[actor].waypoint_path().is_none());
}

#[test]
fn ordinary_move_keeps_float_goal_even_within_one_cell_and_animates_turning() {
    let mut game = game();
    let unit_type = game.type_for(0, Kind::Infantry).unwrap();
    let unit = game.spawn(unit_type, 0, [100.1, 100.2], true);
    game.entities[unit].facing = PI;
    let destination = [108.3, 107.7];
    game.materialize_selection_group(0, &[unit]);
    game.move_to(unit, destination).unwrap();
    let initial = game.entities[unit].position;
    game.step();
    assert!(game.entities[unit].moving());
    assert!(distance_squared(initial, game.entities[unit].position) < f32::EPSILON);
    for _ in 0..100 {
        game.step();
    }
    assert!(distance_squared(game.entities[unit].position, destination) < f32::EPSILON);
    assert!(!game.entities[unit].moving());
    assert!(matches!(game.entities[unit].ai.order, Order::Idle));
}
