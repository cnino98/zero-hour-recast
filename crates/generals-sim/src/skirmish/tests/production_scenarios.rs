//! Paid queues, producer exits and rally continuation scenarios.
use super::*;

#[test]
fn unit_queue_charges_once_and_completes_after_source_duration() {
    let mut game = game();
    game.catalog[0].energy = 1;
    game.update_power();
    game.catalog[1].name = "Worker".into();
    game.catalog[0].buildable_objects = vec!["Worker".into()];
    let builder = game.type_for(0, Kind::Builder).unwrap();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    assert!(game.train(0, tank).is_err());
    assert_eq!(game.players[0].cash, 10_000);
    game.train(0, builder).unwrap();
    assert_eq!(game.players[0].cash, 9800);
    for _ in 0..149 {
        game.step();
    }
    assert_eq!(game.players[0].statistics.units_built, 1);
    assert_eq!(
        game.entities
            .iter()
            .filter(|entity| entity.owner == 0)
            .count(),
        2
    );
    game.step();
    assert_eq!(
        game.entities
            .iter()
            .filter(|entity| entity.owner == 0)
            .count(),
        3
    );
    assert!(game.entities[0].queue.is_empty());
    assert_eq!(game.players[0].cash, 9800);
    assert_eq!(game.players[0].statistics.units_built, 2);
    // Original ProductionUpdate books unit counts, but only upgrades book spent money.
    assert_eq!(game.players[0].statistics.money_spent, game.catalog[0].cost);
}

#[test]
fn rotated_arms_dealer_exits_from_native_points_instead_of_the_trapped_north_cell() {
    let mut game = ground_game();
    // Reproduce the observed isolated-cell connectivity at the installed test's
    // old [795,2225] spawn in this fixture's navigation grid.
    let cliffs = [
        Cell { x: 80, y: 222 },
        Cell { x: 79, y: 223 },
        Cell { x: 78, y: 222 },
        Cell { x: 79, y: 221 },
    ];
    game.grid = Grid::new(204, 270, cliffs).unwrap();
    game.configure_movement_terrain(
        crate::terrain::TerrainMap::classify(204, 270, cliffs, []).unwrap(),
    )
    .unwrap();
    let factory_type = game.type_for(1, Kind::Factory).unwrap();
    game.catalog[factory_type].energy = 1;
    let tank_type = game.type_for(1, Kind::Tank).unwrap();
    let factory = &mut game.catalog[factory_type];
    factory.geometry.major = 40.0;
    factory.geometry.minor = 62.0;
    factory.geometry.height = 25.0;
    factory.geometry.shape = crate::collision_geometry::Shape::Box;
    factory.placement_angle = -3.0 * PI / 4.0;
    factory.factory_bib.exit_width = 25.0;
    factory.behavior.production_exit = Some(ProductionExit {
        temporary_stealth_frames: 0,
        use_spawn_rally_point: false,
        queue: None,
        create: [-20.0, -15.0, 0.0],
        rally: [40.0, -15.0, 0.0],
        snap_rally: false,
        extend_rally: true,
    });
    let producer = game.spawn(factory_type, 1, [795.0, 2165.0], true);
    game.update_power();
    game.rebuild_navigation();
    assert!(
        game.navigation
            .path(Cell { x: 79, y: 222 }, Cell { x: 73, y: 222 })
            .is_none()
    );
    let first_new = game.entities.len();
    game.train(producer, tank_type).unwrap();
    for _ in 0..150 {
        game.step();
    }
    assert_eq!(game.entities.len(), first_new + 1);
    let created = &game.entities[first_new];
    let expected =
        super::production_exit::transform_point([795.0, 2165.0], -3.0 * PI / 4.0, [-20.0, -15.0]);
    assert!(distance_squared(created.position, expected) < 0.001);
    assert!(
        game.catalog[factory_type]
            .footprint([795.0, 2165.0], -3.0 * PI / 4.0)
            .contains(created.position)
    );
    assert_eq!(created.ai.ignored_producer, Some(producer));
    assert!(matches!(created.ai.order, Order::Exit(_)));
    let start = created.position;
    // (-135-degree rotation of (40,-15) extended by 20 along its normalized
    // direction) + the native producer position, within source f32 precision.
    let expected_rally = [737.9018, 2139.0464];
    let direction = [expected_rally[0] - start[0], expected_rally[1] - start[1]];
    for _ in 0..900 {
        if game.entities[first_new].ai.ignored_producer.is_none() {
            break;
        }
        game.step();
        let position = game.entities[first_new].position;
        let products = [
            (position[0] - start[0]) * direction[1],
            (position[1] - start[1]) * direction[0],
        ];
        assert!(
            (products[0] - products[1]).abs() < 0.5,
            "Factory quick path must stay on its source segment, not make grid detours"
        );
    }
    let tank = &game.entities[first_new];
    assert!(
        tank.ai.ignored_producer.is_none(),
        "Tank must actually finish its producer-ignored exit path"
    );
    assert_ground_arrival(&game, first_new, expected_rally);
    assert!(
        !game.catalog[factory_type]
            .footprint([795.0, 2165.0], -3.0 * PI / 4.0)
            .contains(tank.position)
    );
    let destination = [tank.position[0] - 60.0, tank.position[1]];
    assert!(game.move_to(first_new, destination).is_ok());
}

#[test]
fn leaving_production_exit_releases_the_producer_ignore_for_new_commands() {
    let mut game = game();
    let factory_type = game.type_for(1, Kind::Factory).unwrap();
    let tank_type = game.type_for(1, Kind::Tank).unwrap();
    let producer = game.spawn(factory_type, 1, [405.0, 405.0], true);
    game.rebuild_navigation();
    let stopped = game
        .spawn_produced_unit(producer, tank_type, false)
        .unwrap();
    game.stop(stopped).unwrap();
    assert!(game.entities[stopped].ai.ignored_producer.is_none());
    assert!(matches!(game.entities[stopped].ai.order, Order::Idle));
    let moved = game
        .spawn_produced_unit(producer, tank_type, false)
        .unwrap();
    game.move_to(moved, [485.0, 405.0]).unwrap();
    assert!(game.entities[moved].ai.ignored_producer.is_none());
    assert!(matches!(game.entities[moved].ai.order, Order::Move(_)));
    let attacking = game
        .spawn_produced_unit(producer, tank_type, false)
        .unwrap();
    game.attack(attacking, 0).unwrap();
    assert!(game.entities[attacking].ai.ignored_producer.is_none());
    assert!(matches!(
        game.entities[attacking].ai.order,
        Order::Attack(0)
    ));
    let supply_type = game.type_for(0, Kind::SupplyCenter).unwrap();
    game.spawn(supply_type, 0, [345.0, 165.0], true);
    let builder_type = game.type_for(0, Kind::Builder).unwrap();
    let collector = game.spawn_produced_unit(0, builder_type, false).unwrap();
    game.update_visibility();
    game.harvest(collector, 0).unwrap();
    assert!(game.entities[collector].ai.ignored_producer.is_none());
    assert!(matches!(
        game.entities[collector].ai.order,
        Order::Harvest(0)
    ));
}

#[test]
fn stopped_unit_can_leave_its_occupied_factory_start_without_restoring_ignore() {
    let mut game = game();
    let factory_type = game.type_for(1, Kind::Factory).unwrap();
    let tank_type = game.type_for(1, Kind::Tank).unwrap();
    let producer = game.spawn(factory_type, 1, [405.0, 405.0], true);
    game.rebuild_navigation();
    let tank = game
        .spawn_produced_unit(producer, tank_type, false)
        .unwrap();
    for _ in 0..5 {
        game.step();
    }
    assert!(
        game.navigation
            .is_blocked(game.cell_at(game.entities[tank].position).unwrap())
    );
    game.stop(tank).unwrap();
    assert!(game.entities[tank].ai.ignored_producer.is_none());
    let destination = [485.0, 405.0];
    game.move_to(tank, destination).unwrap();
    for _ in 0..180 {
        game.step();
    }
    assert!(distance_squared(game.entities[tank].position, destination) < 0.001);
    assert!(game.entities[tank].ai.ignored_producer.is_none());
    assert!(
        game.navigation.is_blocked(Cell { x: 40, y: 40 }),
        "The factory obstruction remains; only the trapped start search may tunnel out"
    );
}

#[test]
fn free_collector_uses_parent_exit_before_earning_supply_income() {
    let mut game = ground_game();
    install_supply_collector_spawn(&mut game);
    let supply_type = game.type_for(0, Kind::SupplyCenter).unwrap();
    game.catalog[supply_type].placement_angle = PI / 2.0;
    game.catalog[supply_type].behavior.production_exit = Some(ProductionExit {
        temporary_stealth_frames: 0,
        use_spawn_rally_point: false,
        queue: None,
        create: [0.0, 0.0, 0.0],
        rally: [0.0, 35.0, 0.0],
        snap_rally: false,
        extend_rally: false,
    });
    let producer = game.spawn(supply_type, 0, [345.0, 175.0], true);
    game.native_build_complete(producer);
    game.rebuild_navigation();
    let collector = game.entities.len();
    let cash = game.players[0].cash;
    game.step();
    assert_eq!(game.entities.len(), collector + 1);
    assert!(distance_squared(game.entities[collector].position, [345.0, 175.0]) < 0.001);
    let Order::Exit(rally) = game.entities[collector].ai.order else {
        panic!("Free collector must use its parent's production exit");
    };
    assert!(distance_squared([rally[0], rally[1]], [310.0, 175.0]) < 0.001);
    assert_eq!(game.entities[collector].ai.ignored_producer, Some(producer));
    assert_eq!(game.players[0].cash, cash);
    for _ in 0..1800 {
        game.step();
    }
    assert!(game.entities[collector].ai.ignored_producer.is_none());
    assert!(
        game.players[0].cash > cash,
        "Collector must leave and deliver real supply boxes"
    );
    assert_eq!(
        game.entities
            .iter()
            .filter(
                |entity| entity.owner == 0 && game.catalog[entity.type_index].kind == Kind::Builder
            )
            .count(),
        2
    );
}

#[test]
fn factory_exit_rectangle_prevents_a_building_from_blocking_the_native_exit() {
    let mut game = game();
    let factory_type = game.type_for(0, Kind::Factory).unwrap();
    let barracks_type = game.type_for(0, Kind::Barracks).unwrap();
    let factory = &mut game.catalog[factory_type];
    factory.geometry.shape = crate::collision_geometry::Shape::Box;
    factory.geometry.major = 40.0;
    factory.geometry.minor = 62.0;
    factory.placement_angle = -3.0 * PI / 4.0;
    factory.factory_bib.exit_width = 25.0;
    let barracks = &mut game.catalog[barracks_type];
    barracks.geometry.shape = crate::collision_geometry::Shape::Box;
    barracks.geometry.major = 5.0;
    barracks.geometry.minor = 5.0;
    let center = [405.0, 405.0];
    let blocker = super::production_exit::transform_point(center, -3.0 * PI / 4.0, [55.0, 0.0]);
    game.spawn(barracks_type, 0, blocker, true);
    assert!(!game.can_place(factory_type, center));
    game.catalog[factory_type].factory_bib.exit_width = 0.0;
    assert!(
        game.can_place(factory_type, center),
        "Only the native reserved exit area intersects the blocker"
    );
}

#[test]
fn idle_scan_honors_flag_cadence_and_human_does_not_chase() {
    let mut game = ground_game();
    game.ai_rules.force_idle_frames = 5;
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let worker = game.type_for(1, Kind::Builder).unwrap();
    game.catalog[tank].ai.acquisition &= !crate::skirmish::UnitAi::IDLE;
    let actor = game.spawn(tank, 0, [305.0, 405.0], true);
    let target = game.spawn(worker, 1, [405.0, 405.0], true);
    for _ in 0..10 {
        game.step();
    }
    assert!(matches!(game.entities[actor].ai.order, Order::Idle));
    game.catalog[tank].ai.acquisition |= crate::skirmish::UnitAi::IDLE;
    game.stop(actor).unwrap();
    for _ in 0..4 {
        game.step();
    }
    assert!(matches!(game.entities[actor].ai.order, Order::Idle));
    game.step();
    assert!(matches!(game.entities[actor].ai.order, Order::Attack(id) if id == target));
    game.set_object_position(target, [505.0, 405.0, 0.0]);
    game.update_ground_contacts();
    let origin = game.entities[actor].position;
    game.step();
    assert!(matches!(game.entities[actor].ai.order, Order::Idle));
    assert!(distance_squared(origin, game.entities[actor].position) < f32::EPSILON);
    game.attack(actor, target).unwrap();
    for _ in 0..90 {
        game.step();
    }
    assert!(distance_squared(origin, game.entities[actor].position) > 100.0);
}

#[test]
fn produced_unit_completes_native_exit_before_following_user_rally() {
    let mut game = ground_game();
    let builder = game.type_for(0, Kind::Builder).unwrap();
    game.set_rally_point(0, [405.0, 405.0, 0.0]).unwrap();
    let path = game.producer_rally_path(0).unwrap();
    assert_eq!(path.len(), 3);
    assert!(distance_squared([path[1][0], path[1][1]], [220.0, 305.0]) < 0.001);
    let actor = game.spawn_produced_unit(0, builder, false).unwrap();
    let Order::Exit(natural) = game.entities[actor].ai.order else {
        panic!("Missing exit order")
    };
    assert!(distance_squared([natural[0], natural[1]], [240.0, 305.0]) < 0.001);
    let user_rally = game.entities[actor]
        .ai
        .waypoints
        .points
        .get(1)
        .copied()
        .unwrap();
    for _ in 0..900 {
        game.step();
        // A produced GLA worker resumes source supply scanning after its exit
        // finishes. Observe exit completion before that next order moves it.
        if !matches!(game.entities[actor].ai.order, Order::Exit(_)) {
            break;
        }
    }
    assert!(game.entities[actor].ai.ignored_producer.is_none());
    assert_ground_arrival(&game, actor, [user_rally[0], user_rally[1]]);
}

#[test]
fn native_barracks_exit_has_an_open_diagonal_when_cardinal_goals_hit_buildings() {
    let mut game = ground_game();
    game.grid = Grid::new(300, 300, []).unwrap();
    game.movement_terrain = crate::terrain::TerrainMap::classify(300, 300, [], []).unwrap();
    let barracks = game.type_for(1, Kind::Barracks).unwrap();
    let factory = game.type_for(1, Kind::Factory).unwrap();
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    // Installed GLABarracks and GLAArmsDealer geometry at the observed legal
    // Tournament Desert diagnostic placements. Preserve both source exit points.
    for (kind, major, minor) in [(barracks, 42.0, 52.0), (factory, 40.0, 62.0)] {
        game.catalog[kind].geometry.major = major;
        game.catalog[kind].geometry.minor = minor;
        game.catalog[kind].geometry.shape = crate::collision_geometry::Shape::Box;
        game.catalog[kind].placement_angle = -135.0_f32.to_radians();
    }
    game.catalog[barracks]
        .behavior
        .production_exit
        .as_mut()
        .unwrap()
        .rally = [42.0, 0.0, 0.0];
    let producer = game.spawn(barracks, 1, [855.0, 2225.0], true);
    game.spawn(factory, 1, [775.0, 2145.0], true);
    game.rebuild_navigation();
    let unit = game.spawn_produced_unit(producer, infantry, false).unwrap();
    for _ in 0..300 {
        if !matches!(game.entities[unit].ai.order, Order::Exit(_)) {
            break;
        }
        game.step();
    }
    let start = game.entities[unit].position;
    assert_ground_arrival(&game, unit, [811.159_36, 2_181.159_4]);
    assert!(!game.navigation.is_blocked(game.cell_at(start).unwrap()));
    for delta in [[60.0, 0.0], [0.0, 60.0], [-60.0, 0.0], [0.0, -60.0]] {
        let goal = [start[0] + delta[0], start[1] + delta[1]];
        assert!(game.navigation.is_blocked(game.cell_at(goal).unwrap()));
        assert!(game.movement_path(unit, start, goal).is_none());
    }
    game.move_to(unit, [start[0] + 60.0, start[1] - 60.0])
        .unwrap();
    for _ in 0..300 {
        game.step();
    }
    assert!(distance_squared(game.entities[unit].position, start) > 100.0);
    assert!(matches!(game.entities[unit].ai.order, Order::Idle));
}
