//! Warehouse selection, collector docking and delivery scenarios.
use super::*;

#[test]
fn deleted_pile_releases_its_build_keepout_but_empty_warehouse_does_not() {
    let mut game = game();
    let supply_type = game.type_for(0, Kind::SupplyCenter).unwrap();
    let position = [245.0, 175.0];
    assert!(!game.can_place(supply_type, position));
    game.supplies[0].boxes = 0;
    assert!(!game.can_place(supply_type, position));
    let warehouse = game.supplies[0].object;
    let kind = game.entities[warehouse].type_index;
    game.catalog[kind]
        .supply
        .warehouse
        .as_mut()
        .unwrap()
        .delete_when_empty = true;
    game.destroy_maintenance_object(warehouse);
    // GameLogic::destroyObject queues the destructor. Object::~Object removes
    // the pathfinder obstacle only when that queue is drained.
    assert!(!game.can_place(supply_type, position));
    game.process_update_destruction();
    assert!(game.can_place(supply_type, position));
}

#[test]
fn loaded_collector_can_return_after_depot_empties_and_placement_preserves_access() {
    let mut game = ground_game();
    let supply = game.type_for(0, Kind::SupplyCenter).unwrap();
    let cash = game.players[0].cash;
    assert!(game.build(1, supply, game.supply_position(0)).is_err());
    assert_eq!(game.players[0].cash, cash);
    let site = game.placement_near(supply, [185.0, 245.0]).unwrap();
    let center = game.spawn(supply, 0, site, true);
    game.native_build_complete(center);
    game.update_visibility();
    game.entities[1].cargo = 1; // A collector stopped after picking up the final box.
    game.supplies[0].boxes = 0;
    assert!(game.harvest(1, 0).is_err());
    game.deliver_supplies(1, center).unwrap();
    assert!(matches!(game.entities[1].ai.order, Order::ReturnSupply));
    for _ in 0..600 {
        game.step();
        // Observe this delivery before native autopilot begins the next trip.
        if game.entities[1].cargo == 0 {
            break;
        }
    }
    assert_eq!(game.entities[1].cargo, 0);
    assert_eq!(game.players[0].cash, cash + 75);
    assert!(game.harvest(1, 0).is_err());
}

#[test]
fn collector_docking_flags_follow_entry_processing_exit_and_cancel() {
    use super::docking_flags::{ACTIVE, BEGINNING, DOCKING, ENDING};
    let mut game = ground_game();
    game.harvest(1, 0).unwrap();
    let mut beginning_seen = false;
    let mut active_seen = false;
    for _ in 0..900 {
        game.step();
        let flags = game.entities[1].docking_flags;
        if flags & BEGINNING != 0 {
            beginning_seen = true;
            assert!(flags & DOCKING != 0);
            assert!(game.entities[game.supplies[0].object].docking_flags & BEGINNING != 0);
            assert!(flags & ACTIVE == 0);
        }
        if flags & ACTIVE != 0 {
            active_seen = true;
            assert!(flags & DOCKING != 0);
            assert!(game.entities[game.supplies[0].object].docking_flags & ACTIVE != 0);
        }
        if flags & ENDING != 0 {
            assert!(beginning_seen && active_seen);
            assert_eq!(flags & (DOCKING | ACTIVE), 0);
            assert_eq!(game.entities[1].cargo, 1);
            assert!(game.entities[game.supplies[0].object].docking_flags & ENDING != 0);
            break;
        }
    }
    assert!(game.entities[1].docking_flags & ENDING != 0);
    game.harvest(1, 0).unwrap();
    for _ in 0..900 {
        game.step();
        if game.entities[1].docking_flags & ACTIVE != 0 {
            game.stop(1).unwrap();
            let flags = game.entities[1].docking_flags;
            assert_eq!(flags, 0);
            let flags = game.entities[game.supplies[0].object].docking_flags;
            assert_eq!(flags, 0);
            return;
        }
    }
    panic!("collector did not begin its second source docking");
}

#[test]
fn direct_supply_commands_replace_the_single_preferred_dock() {
    let mut game = game();
    let supply_type = game.type_for(0, Kind::SupplyCenter).unwrap();
    let near = game.spawn(supply_type, 0, [225.0, 305.0], true);
    let far = game.spawn(supply_type, 0, [405.0, 205.0], true);
    game.native_build_complete(near);
    game.native_build_complete(far);
    game.update_visibility();
    game.entities[1].cargo = 1;
    assert_eq!(game.closest_supply_center(1), Some(near));
    game.deliver_supplies(1, far).unwrap();
    assert_eq!(game.closest_supply_center(1), Some(far));
    game.harvest(1, 0).unwrap();
    assert_eq!(game.closest_supply_center(1), Some(near));
    assert!(matches!(game.entities[1].ai.order, Order::Harvest(0)));
    game.entities[1].cargo = 0;
    assert!(game.deliver_supplies(1, far).is_err());
}

#[test]
fn depleted_supply_releases_dock_and_retargets_within_source_scan_distance() {
    let mut game = ground_game();
    // A human collector only considers a revealed warehouse.
    game.spawn(1, 0, [585.0, 130.0], true);
    game.update_visibility();
    let supply_type = game.type_for(0, Kind::SupplyCenter).unwrap();
    let site = game.placement_near(supply_type, [185.0, 245.0]).unwrap();
    let center = game.spawn(supply_type, 0, site, true);
    game.native_build_complete(center);
    game.update_visibility();
    game.supplies[0].boxes = 1;
    let warehouse = game.supplies[0].object;
    let kind = game.entities[warehouse].type_index;
    game.catalog[kind]
        .supply
        .warehouse
        .as_mut()
        .unwrap()
        .delete_when_empty = true;
    game.harvest(1, 0).unwrap();
    let initial = game.players[0].cash;
    for _ in 0..900 {
        game.step();
        if game.players[0].cash > initial && matches!(game.entities[1].ai.order, Order::Harvest(1))
        {
            break;
        }
    }
    assert_eq!(game.supplies[0].boxes, 0);
    assert!(game.players[0].cash >= initial + 75);
    assert_eq!(game.best_supply(1), Some(1));
    assert!(matches!(game.entities[1].ai.order, Order::Harvest(1)));
    assert!(matches!(
        game.entities[1].ai.docking.as_ref().map(|dock| dock.target),
        Some(economy::DockTarget::Warehouse(1))
    ));
}

#[test]
fn a_small_pile_disappearing_during_approach_cancels_its_reservation() {
    let mut game = ground_game();
    // A human collector only considers a revealed warehouse.
    game.spawn(1, 0, [585.0, 130.0], true);
    game.update_visibility();
    let warehouse = game.supplies[0].object;
    let kind = game.entities[warehouse].type_index;
    game.catalog[kind]
        .supply
        .warehouse
        .as_mut()
        .unwrap()
        .delete_when_empty = true;
    game.harvest(1, 0).unwrap();
    game.step();
    assert!(game.entities[1].ai.docking.is_some());
    // Another collector takes the last box while this one is approaching.
    game.supplies[0].boxes = 1;
    let collector_type = game.entities[1].type_index;
    let other = game.spawn(collector_type, 0, game.supply_position(0), true);
    assert!(!game.native_warehouse_action(0, other));
    for _ in 0..300 {
        game.step();
        if matches!(game.entities[1].ai.order, Order::Harvest(1)) {
            break;
        }
    }
    assert!(matches!(game.entities[1].ai.order, Order::Harvest(1)));
    assert!(matches!(
        game.entities[1].ai.docking.as_ref().map(|dock| dock.target),
        Some(economy::DockTarget::Warehouse(1))
    ));
    assert_eq!(game.entities[1].cargo, 0);
}

#[test]
fn docked_builder_preserves_source_percent_arithmetic_at_completion_boundary() {
    let mut game = ground_game();
    game.catalog[0].energy = 1;
    game.update_power();
    game.step();
    let barracks = game.type_for(0, Kind::Barracks).unwrap();
    let site = [275.0, 305.0];
    game.set_object_position(1, [310.0, 305.0, 0.0]);
    let building = game.build(1, barracks, site).unwrap();
    for _ in 0..300 {
        game.step();
        if game.entities[building].construction_percent > 0.0 {
            break;
        }
    }
    assert_eq!(
        game.entities[building].construction_percent.to_bits(),
        (100.0_f32 / 300.0).to_bits()
    );
    for _ in 1..299 {
        game.step();
    }
    assert!(!game.entities[building].complete());
    game.step();
    assert!(
        game.entities[building].complete(),
        "Source adds100/300 percent each frame; normalized1/300 accumulates a different rounding result"
    );
}
