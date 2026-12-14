//! Builder approach, placement and completion scenarios.
use super::*;

#[test]
fn construction_pays_once_then_grants_one_collector_and_deposits_supplies() {
    let mut game = ground_game();
    install_supply_collector_spawn(&mut game);
    game.catalog[0].energy = 1;
    game.update_power();
    game.step();
    let supply = game.type_for(0, Kind::SupplyCenter).unwrap();
    let worker = 1;
    let original_cash = game.players[0].cash;
    assert!(game.build(worker, supply, [-10.0, 100.0]).is_err());
    assert_eq!(game.players[0].cash, original_cash);
    let site = game.placement_near(supply, [185.0, 215.0]).unwrap();
    let building = game.build(worker, supply, site).unwrap();
    assert_eq!(
        game.players[0].cash,
        original_cash - game.catalog[supply].cost
    );
    assert!((game.entities[building].health - 1.0).abs() < f32::EPSILON);
    for _ in 0..1800 {
        game.step();
    }
    assert!(game.entities[building].complete());
    assert_eq!(
        game.entities
            .iter()
            .filter(
                |entity| entity.owner == 0 && game.catalog[entity.type_index].kind == Kind::Builder
            )
            .count(),
        2
    );
    let earned = game.players[0].cash - (original_cash - game.catalog[supply].cost);
    assert!(
        earned >= 75,
        "The free worker must finish an actual pickup/dropoff cycle"
    );
    assert_eq!(earned % 75, 0);
    assert_eq!(game.players[0].statistics.money_earned, earned);
    assert_eq!(
        game.players[0].statistics.money_spent,
        game.catalog[supply].cost + game.catalog[0].cost
    );
    assert_eq!(game.players[0].statistics.buildings_built, 2);
    assert_eq!(game.players[0].statistics.units_built, 2);
    assert!(game.supplies[0].boxes < 400);
}

#[test]
fn failed_nested_dozer_move_keeps_the_native_construction_task() {
    let mut game = ground_game();
    game.catalog[0].energy = 1;
    game.update_power();
    // Native task selection uses zero as "no order"; issue this player command
    // after the first real frame and reveal the build site with a real scout.
    game.step();
    let scout = game.type_for(0, Kind::Infantry).unwrap();
    game.spawn(scout, 0, [345.0, 185.0], true);
    game.update_visibility();
    let building_type = game.type_for(0, Kind::Barracks).unwrap();
    let site = game.placement_near(building_type, [345.0, 105.0]).unwrap();
    let building = game.build(1, building_type, site).unwrap();

    let wall = (0..60).map(|y| Cell { x: 25, y });
    game.grid = Grid::new(80, 60, wall.clone()).unwrap();
    game.configure_movement_terrain(
        crate::terrain::TerrainMap::classify(80, 60, wall, []).unwrap(),
    )
    .unwrap();
    let initial_position = game.entities[1].position;
    assert!(game.movement_path(1, initial_position, site).is_none());
    for _ in 0..30 {
        game.step();
    }
    // The primary movement can fail and become Idle. The separate native task
    // remains assigned, rather than being represented by the old Order::Build.
    assert_eq!(game.entities[1].build_task_target(), Some(building));
    assert!(
        initial_position[0] < 250.0 && game.entities[1].position[0] < 250.0,
        "builder crossed the cliff barrier"
    );
    assert!(game.entities[building].awaiting_construction());
    game.grid = Grid::new(80, 60, []).unwrap();
    game.configure_movement_terrain(crate::terrain::TerrainMap::classify(80, 60, [], []).unwrap())
        .unwrap();
    for _ in 0..900 {
        game.step();
        if game.entities[building].complete() {
            break;
        }
    }
    assert!(game.entities[building].complete());
}

#[test]
fn source_dozer_and_rotated_power_plant_geometry_reaches_a_build_dock() {
    let mut game = ground_game();
    game.grid = Grid::new(120, 100, []).unwrap();
    game.movement_terrain = crate::terrain::TerrainMap::classify(120, 100, [], []).unwrap();
    // Installed AmericaVehicleDozer and AmericaPowerPlant footprint values,
    // at the actual positions from the failed Tournament Desert command check.
    game.catalog[1].geometry.shape = crate::collision_geometry::Shape::Box;
    game.catalog[1].geometry.major = 15.0;
    game.catalog[1].geometry.minor = 10.0;
    game.set_object_position(1, [925.0, 545.0, 0.0]);
    let building_type = game.type_for(0, Kind::SupplyCenter).unwrap();
    game.catalog[building_type].geometry.shape = crate::collision_geometry::Shape::Box;
    game.catalog[building_type].geometry.major = 22.0;
    game.catalog[building_type].geometry.minor = 30.0;
    game.catalog[building_type].placement_angle = -std::f32::consts::FRAC_PI_4;
    game.catalog[building_type].energy = 5;
    game.rebuild_navigation();
    let power = game.players[0].power;
    let position = [845.0, 705.0];
    let scout = game.type_for(0, Kind::Infantry).unwrap();
    game.spawn(scout, 0, [845.0, 605.0], true);
    game.configure_visibility(visibility::VisibilityRules {
        enable_player_observer: false,
        cell_size: 40.0,
        unlook_persist_frames: 30,
        use_shroud: true,
    })
    .unwrap();
    game.step();
    let building = game.build(1, building_type, position).unwrap();
    game.step(); // Idle selects the new task.
    game.step(); // Pick submits the nested move to the selected dock.
    let Order::Move(dock) = game.entities[1].ai.order else {
        panic!("Missing nested move to the selected dock")
    };
    assert_eq!(game.entities[1].build_task_target(), Some(building));
    assert!(game.movement_path(1, [925.0, 545.0], dock).is_some());
    for _ in 0..1800 {
        game.step();
        if game.entities[building].complete() {
            break;
        }
    }
    assert!(game.entities[building].complete());
    let goal = game.path_position(1, game.movement_cell(1, dock).unwrap());
    assert_ground_arrival(&game, 1, goal);
    assert_eq!(game.players[0].power, power + 5);
}

#[test]
fn build_clear_path_uses_terrain_connectivity_without_structure_goal_restrictions() {
    let mut game = game();
    game.entities[1].position = [105.0, 105.0];
    game.grid = Grid::new(80, 60, (0..60).map(|y| Cell { x: 40, y })).unwrap();
    game.navigation = game.grid.with_obstacles((0..60).map(|y| Cell { x: 20, y }));
    assert!(
        game.movement_path(1, [105.0, 105.0], [305.0, 105.0])
            .is_none()
    );
    assert!(game.build_site_reachable(1, [305.0, 105.0]));
    assert!(!game.build_site_reachable(1, [505.0, 105.0]));
}

#[test]
fn rotated_non_square_building_checks_its_actual_corners_and_navigation_cells() {
    let mut game = game();
    let factory = game.type_for(0, Kind::Factory).unwrap();
    // Installed GLAArmsDealer geometry and placement orientation.
    game.catalog[factory].geometry.major = 40.0;
    game.catalog[factory].geometry.minor = 62.0;
    game.catalog[factory].geometry.shape = crate::collision_geometry::Shape::Box;
    game.catalog[factory].placement_angle = (-135.0_f32).to_radians();
    let position = [385.0, 305.0];
    assert!(game.can_place(factory, position));
    let corner_cell = Cell { x: 44, y: 29 };
    assert!(
        game.catalog[factory]
            .footprint(position, game.catalog[factory].placement_angle)
            .contains(cell_center(corner_cell))
    );
    game.grid = Grid::new(80, 60, [corner_cell]).unwrap();
    assert!(
        !game.can_place(factory, position),
        "The long rotated edge reaches beyond the old major-radius square"
    );
    // A cell in the axis-aligned bounding box but outside the rotated shape is legal.
    game.grid = Grid::new(80, 60, [Cell { x: 33, y: 24 }]).unwrap();
    assert!(game.can_place(factory, position));
    game.layout.obstacles.push(Footprint {
        position: cell_center(corner_cell),
        angle: 0.0,
        major: 3.0,
        minor: 3.0,
        shape: crate::collision_geometry::Shape::Box,
    });
    assert!(!game.can_place(factory, position));
    game.layout.obstacles.clear();
    game.spawn(factory, 0, position, true);
    game.rebuild_navigation();
    assert!(game.navigation.is_blocked(corner_cell));
}

#[test]
fn supply_build_border_uses_source_flag_and_expanded_rotated_depot() {
    let mut game = game();
    let supply = game.type_for(0, Kind::SupplyCenter).unwrap();
    let factory = game.type_for(0, Kind::Factory).unwrap();
    let point = [295.0, 165.0];
    let existing: Vec<_> = game.supplies.iter().map(|supply| supply.object).collect();
    for object in existing {
        game.destroy_maintenance_object(object);
    }
    game.process_update_destruction();
    let source = fixture_warehouse(&mut game, [405.0, 165.0], 50.0, 400, false);
    let object = game.supplies[source].object;
    let kind = game.entities[object].type_index;
    game.catalog[kind].geometry.shape = crate::collision_geometry::Shape::Box;
    game.catalog[kind].geometry.minor = 61.0;
    game.set_object_orientation(object, std::f32::consts::FRAC_PI_4);
    game.unregister_object_obstacle(object);
    game.restore_object_obstacle(object);
    assert!(
        !game.can_place(supply, point),
        "Supply center overlaps the expanded source dock rectangle"
    );
    assert!(
        game.can_place(factory, point),
        "An object without CANNOT_BUILD_NEAR_SUPPLIES must not receive the invented global keepout"
    );
    game.rules.supply_build_border = 0.0;
    assert!(game.can_place(supply, point));
}

#[test]
fn dozer_model_conditions_follow_docking_cancellation_and_completion() {
    let mut game = ground_game();
    game.catalog[0].energy = 1;
    game.update_power();
    game.step();
    let building_type = game.type_for(0, Kind::Barracks).unwrap();
    let site = game.placement_near(building_type, [260.0, 250.0]).unwrap();
    let building = game.build(1, building_type, site).unwrap();
    assert!(game.entities[building].awaiting_construction());
    assert!(!game.entities[building].partially_constructed());
    for _ in 0..500 {
        game.step();
        if game.entities[1].actively_constructing() {
            break;
        }
    }
    assert!(game.entities[1].actively_constructing());
    assert!(game.entities[building].actively_being_constructed());
    assert!(game.entities[building].partially_constructed());
    assert!(!game.entities[building].awaiting_construction());
    game.stop(1).unwrap();
    assert!(!game.entities[1].actively_constructing());
    // Pinned internalTaskCompleteOrCancelled intentionally leaves crane animation active.
    assert!(game.entities[building].actively_being_constructed());
    game.assist_build(1, building).unwrap();
    for _ in 0..500 {
        game.step();
    }
    assert!(game.entities[building].complete());
    assert!(!game.entities[building].actively_being_constructed());
    assert!(!game.entities[building].partially_constructed());
}
