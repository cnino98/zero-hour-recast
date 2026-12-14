use crate::grid::{Cell, LayerCell, ZoneCellChange, ZoneModification};
use crate::skirmish::{Kind, Skirmish, tests};
use crate::terrain::{BridgeGeometry, CellType, TerrainMap};
use std::sync::Arc;

fn fixture() -> (Skirmish, usize, u8) {
    let mut game = tests::game();
    game.clear_match_state();
    game.initialize_map_side_players().unwrap();
    let mut terrain = TerrainMap::classify(80, 60, (0..60).map(|y| Cell { x: 40, y }), []).unwrap();
    let layer = terrain
        .add_bridge(
            BridgeGeometry {
                from: [120.0, 100.0, 20.0],
                to: [280.0, 100.0, 20.0],
                corners: [
                    [120.0, 70.0, 20.0],
                    [120.0, 130.0, 20.0],
                    [280.0, 70.0, 20.0],
                    [280.0, 130.0, 20.0],
                ],
            },
            |_| 0.0,
        )
        .unwrap();
    game.grid = crate::grid::Grid::new(80, 60, terrain.blocked_ground_cells()).unwrap();
    game.configure_movement_terrain(terrain).unwrap();
    let infantry = game.type_for(0, Kind::Infantry).unwrap();
    let actor = game.spawn(infantry, 0, [105.0, 445.0], true);
    game.refresh_occupancy();
    game.navigation.recalculate_source_zones();
    (game, actor, layer)
}

fn rejected_without_search(game: &mut Skirmish, actor: usize, target: [f32; 3]) {
    let before = game.layer_path_info().remove(&1).unwrap();
    let result = game.movement_path_world(actor, game.entities[actor].position, target);
    assert!(result.route.is_none());
    assert_eq!(result.cells, 0);
    assert!(result.info_cleanup.is_empty());
    assert!(result.retained_infos.is_empty());
    let after = game.layer_path_info().remove(&1).unwrap();
    assert_eq!(before.info_available, after.info_available);
    assert!(Arc::ptr_eq(
        &before.shared_info.unwrap().1,
        &after.shared_info.unwrap().1
    ));
}

#[test]
fn disconnected_endpoints_with_an_unrelated_bridge_reject_before_search_and_info() {
    let (mut game, actor, _) = fixture();
    assert!(game.navigation.has_bridge_layers());
    assert!((0..60).all(|y| game.navigation.is_blocked(Cell { x: 40, y })));
    assert!(!game.navigation.is_blocked(Cell { x: 10, y: 44 }));
    assert!(!game.navigation.is_blocked(Cell { x: 65, y: 44 }));
    assert!(
        !game
            .navigation
            .quick_path_exists(1, Cell { x: 10, y: 44 }, Cell { x: 65, y: 44 })
    );
    // AIPathfind::findPath rejects before hierarchical INFO allocation, even
    // though both endpoints are clear and another part of the map has a bridge.
    rejected_without_search(&mut game, actor, [655.0, 445.0, 0.0]);
}

#[test]
fn ordinary_path_keeps_connected_ground_to_deck_and_deck_to_ground_routes() {
    let (mut game, actor, layer) = fixture();
    game.set_object_position(actor, [85.0, 105.0, 0.0]);
    game.refresh_occupancy();
    let result = game.movement_path_world(actor, [85.0, 105.0], [185.0, 105.0, 20.0]);
    let route = result.route.unwrap();
    assert_eq!(route.raw.first().unwrap().layer, 1);
    assert_eq!(route.raw.last().unwrap().layer, layer);
    game.entities[actor].layer = layer;
    game.set_object_position(actor, [185.0, 105.0, 20.0]);
    game.refresh_occupancy();
    let result = game.movement_path_world(actor, [185.0, 105.0], [325.0, 105.0, 0.0]);
    let route = result.route.unwrap();
    assert_eq!(route.raw.first().unwrap().layer, layer);
    assert_eq!(route.raw.last().unwrap().layer, 1);
}

#[test]
fn ordinary_path_preserves_ignored_obstacle_destination() {
    let (mut game, actor, _) = fixture();
    let building = game.type_for(0, Kind::Factory).unwrap();
    let building = game.spawn(building, 0, [305.0, 445.0], true);
    game.rebuild_navigation();
    game.navigation.recalculate_source_zones();
    rejected_without_search(&mut game, actor, [305.0, 445.0, 0.0]);
    game.entities[actor].ai.ignored_producer = Some(building);
    let result = game.movement_path_world(actor, [105.0, 445.0], [305.0, 445.0, 0.0]);
    let route = result.route.unwrap();
    assert!(
        route
            .raw
            .last()
            .is_some_and(|node| node.cell == Cell { x: 30, y: 44 })
    );
}

#[test]
fn uninitialized_obstacle_source_keeps_native_false_positive_until_zone_recalculation() {
    let (mut game, actor, _) = fixture();
    let building = game.type_for(0, Kind::Factory).unwrap();
    game.spawn(building, 0, [105.0, 445.0], true);
    game.rebuild_navigation();
    let start = Cell { x: 10, y: 44 };
    assert!(game.navigation.is_obstacle(start));
    // Native footprint classification resets INFO's zone before the deferred
    // zone rebuild. Zero Hour explicitly accepts this uninitialized source.
    let previous = game.navigation.clone();
    game.navigation.inherit_source_zones(
        &previous,
        &[ZoneModification {
            update_bounds: None,
            cells: vec![ZoneCellChange {
                cell: start,
                kind: CellType::Obstacle,
                fence: false,
                reset_zone: true,
            }],
            post_cells: vec![],
            pinched: vec![],
            force_dirty: true,
        }],
    );
    let goal = LayerCell {
        cell: Cell { x: 65, y: 44 },
        layer: 1,
    };
    assert!(game.navigation.quick_path_exists_layers(
        1,
        LayerCell {
            cell: start,
            layer: 1
        },
        goal
    ));
    let result = game.movement_path_world(actor, [105.0, 445.0], [655.0, 445.0, 0.0]);
    assert!(result.route.is_none());
    assert!(result.cells > 0);
    game.navigation.recalculate_source_zones();
    rejected_without_search(&mut game, actor, [655.0, 445.0, 0.0]);
}

#[test]
fn ordinary_path_rejects_unclipped_outside_destination_before_hierarchy() {
    let (mut game, actor, _) = fixture();
    // validMovementPosition truncates the destination toward zero, whereas
    // getClippedCell independently clamps the source to the map boundary.
    assert!(game.quick_path_exists(actor, [105.0, 445.0, 0.0], [-9.0, 445.0, 0.0]));
    assert!(game.quick_path_exists(actor, [-25.0, 445.0, 0.0], [105.0, 445.0, 0.0]));
    rejected_without_search(&mut game, actor, [105.0, 605.0, 0.0]);
    rejected_without_search(&mut game, actor, [-10.0, 445.0, 0.0]);
}
