use crate::skirmish::{Kind, spawn::Rules, tests};

#[test]
fn completed_supply_center_creates_exactly_one_authored_collector_without_kind_guessing() {
    let mut game = tests::ground_game();
    let supply = game.type_for(0, Kind::SupplyCenter).unwrap();
    let guessed = game.type_for(0, Kind::Builder).unwrap();
    tests::install_supply_exit(&mut game.catalog[supply]);
    let mut collector = tests::fixture_type(game.catalog[guessed].faction, Kind::Builder);
    collector.name = "AuthoredFreeCollector".into();
    collector.locomotor.ground = Some(crate::skirmish::ground_movement::tests::ground_rules(
        crate::skirmish::locomotor::GroundAppearance::Legs,
    ));
    let authored = game.catalog.len();
    game.catalog.push(collector);
    game.catalog[supply].behavior.spawns.push(Rules {
        templates: vec!["AuthoredFreeCollector".into()],
        count: 1,
        replace_frames: 0,
        flags: Rules::ONE_SHOT | Rules::FREE_WILL,
        initial_burst: 0,
        conditions: tests::death_conditions(),
    });
    tests::register_update(&mut game.catalog[supply], "SpawnBehavior");
    game.catalog[supply]
        .behavior_modules
        .last_mut()
        .unwrap()
        .interfaces |= 6;
    game.catalog[0].energy = 1;
    game.update_power();
    // Native Dozer task recency excludes frame-zero commands.
    game.step();
    let site = game.placement_near(supply, [185.0, 215.0]).unwrap();
    let depot = game.build(1, supply, site).unwrap();
    assert!(!game.entities[depot].complete());
    assert!(game.spawned_children(depot).is_empty());
    let paid_cash = game.players[0].cash;
    for _ in 0..1800 {
        game.step();
    }
    assert!(
        game.entities[depot].complete(),
        "progress={} worker_position={:?} worker_constructing={} depot_position={:?}",
        game.entities[depot].build_progress,
        game.entities[1].position,
        matches!(game.entities[1].ai.order, crate::skirmish::Order::Build(id) if id == depot),
        game.entities[depot].position
    );
    let collectors: Vec<_> = game
        .entities
        .iter()
        .enumerate()
        .filter(|(_, actor)| actor.producer == Some(depot))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        collectors.len(),
        1,
        "one authored SpawnBehavior must create one collector"
    );
    let child = collectors[0];
    assert_eq!(game.entities[child].type_index, authored);
    assert_ne!(game.entities[child].type_index, guessed);
    assert_eq!(game.spawned_children(depot), [child]);
    assert_eq!(game.entities[child].owner, 0);
    assert!(game.entities[child].contained_by().is_none());
    assert!(
        game.players[0].cash > paid_cash,
        "free-will collector must earn actual supply income"
    );
}
