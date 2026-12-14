use super::*;
use std::{collections::BTreeSet, sync::Arc};

fn event(cell: Cell, kind: CellType, fence: bool) -> ZoneModification {
    ZoneModification {
        cells: vec![ZoneCellChange {
            cell,
            kind,
            fence,
            reset_zone: true,
        }],
        update_bounds: Some([[i32::from(cell.x), i32::from(cell.y)]; 2]),
        post_cells: Vec::new(),
        pinched: Vec::new(),
        force_dirty: true,
    }
}

fn eager(
    base: &Grid,
    terrain: &TerrainMap,
    previous: &Grid,
    obstacles: &BTreeSet<Cell>,
    fences: &BTreeSet<LayerCell>,
    changes: &[ZoneModification],
) -> Grid {
    let mut next = base.clone().with_navigation_obstacles(
        obstacles.iter().copied(),
        terrain,
        [],
        fences.iter().copied(),
    );
    next.inherit_source_zones(previous, changes);
    next
}

#[test]
fn ordered_footprints_reuse_terrain_and_match_eager_cells_zones_and_routes() {
    let (mut terrain, _) = terrain();
    let mut base = Grid::new(40, 20, terrain.blocked_ground_cells()).unwrap();
    base.restore_ground_terrain(&terrain);
    let mut expected = base.clone().with_navigation_obstacles([], &terrain, [], []);
    expected.recalculate_source_zones();
    let mut actual = expected.clone();
    let original = expected.clone();
    let retained = actual.clone();
    let first = Cell { x: 4, y: 6 };
    let second = Cell { x: 5, y: 6 };
    let fence = Cell { x: 3, y: 4 };
    let pinched = Cell { x: 4, y: 5 };
    let mut obstacles = BTreeSet::new();
    let mut fences = BTreeSet::new();
    for stage in 0..7 {
        let mut changes = Vec::new();
        match stage {
            0 => {
                obstacles.insert(first);
                changes.push(event(first, CellType::Obstacle, false));
            }
            // A second owner overlapping an existing claim does not insert it again.
            1 => {}
            2 => {
                obstacles.remove(&first);
                terrain.clear_path_obstacle(first);
                changes.push(event(first, CellType::Clear, false));
                obstacles.insert(second);
                changes.push(event(second, CellType::Obstacle, false));
            }
            3 => {
                terrain.add_path_rubble(first);
                changes.push(event(first, CellType::Rubble, false));
            }
            4 => {
                obstacles.insert(fence);
                fences.insert(LayerCell {
                    cell: fence,
                    layer: 1,
                });
                changes.push(event(fence, CellType::Obstacle, true));
            }
            5 => {
                obstacles.remove(&second);
                terrain.clear_path_obstacle(second);
                changes.push(event(second, CellType::Clear, false));
                assert!(terrain.remove_path_rubble(first));
                changes.push(event(first, CellType::Clear, false));
            }
            _ => {
                obstacles.remove(&fence);
                fences.clear();
                terrain.clear_path_obstacle(fence);
                changes.push(event(fence, CellType::Clear, false));
            }
        }
        if let Some(last) = changes.last_mut() {
            let value = stage < 5;
            terrain.set_path_pinched(pinched, value);
            last.pinched.push((pinched, value));
        }
        base.clear_ground_barriers(
            changes
                .iter()
                .flat_map(|event| event.cells.iter())
                .filter_map(|change| matches!(change.kind, CellType::Clear).then_some(change.cell)),
        );
        expected = eager(&base, &terrain, &expected, &obstacles, &fences, &changes);
        assert!(actual.can_update_ground_footprints(&terrain));
        actual.update_ground_footprints(obstacles.iter().copied(), &changes);
        same_grid(&expected, &actual);
        crossing(&expected, &actual);
        same_grid(&original, &retained);
        assert!(Arc::ptr_eq(
            &original.ground_heights,
            &actual.ground_heights
        ));
        assert!(Arc::ptr_eq(&original.layers, &actual.layers));
        assert!(Arc::ptr_eq(
            &original.ground_connections,
            &actual.ground_connections
        ));
    }
}

#[test]
fn clear_notifications_remove_original_barriers_without_mutating_retained_routes() {
    let cell = Cell { x: 4, y: 6 };
    let terrain = TerrainMap::classify(40, 20, [], []).unwrap();
    let mut base = Grid::new(40, 20, [cell]).unwrap();
    let mut previous = base
        .clone()
        .with_navigation_obstacles([cell], &terrain, [], []);
    previous.recalculate_source_zones();
    let retained = previous.clone();
    let changes = [event(cell, CellType::Clear, false)];
    base.clear_ground_barriers([cell]);
    let expected = eager(
        &base,
        &terrain,
        &previous,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &changes,
    );
    previous.update_ground_footprints([], &changes);
    same_grid(&expected, &previous);
    assert!(!previous.is_blocked(cell));
    assert!(retained.is_blocked(cell));
    assert!(retained.is_obstacle(cell));
}

#[test]
fn terrain_topology_changes_invalidate_only_the_incremental_path() {
    let (mut terrain, layer) = terrain();
    let base = Grid::new(40, 20, terrain.blocked_ground_cells()).unwrap();
    let wall = crate::skirmish::Footprint {
        position: [105.0, 165.0],
        major: 25.0,
        minor: 15.0,
        shape: crate::collision_geometry::Shape::Box,
        angle: 0.0,
    };
    for stage in 0..8 {
        let mut previous = base.clone().with_navigation_obstacles([], &terrain, [], []);
        previous.recalculate_source_zones();
        assert!(previous.can_update_ground_footprints(&terrain));
        match stage {
            0 => {
                terrain.set_bridge_destroyed(layer, true).unwrap();
            }
            1 => {
                terrain.set_bridge_destroyed(layer, false).unwrap();
            }
            2 => terrain.allocate_wall_layer(80.0, std::slice::from_ref(&wall)),
            3 => terrain.classify_wall_cells(&[]),
            4 => terrain.set_ground_heights(|_| 7.0),
            5 => terrain.reset_path_classification(),
            6 => terrain.reset_bridges(),
            _ => {
                terrain
                    .set_water_classification_heights(vec![0.0; 861], vec![0.0; 800])
                    .unwrap();
                terrain.reclassify_water(&[]);
            }
        }
        assert!(!previous.can_update_ground_footprints(&terrain));
        let expected = eager(
            &base,
            &terrain,
            &previous,
            &BTreeSet::new(),
            &BTreeSet::new(),
            &[],
        );
        assert!(expected.can_update_ground_footprints(&terrain));
        // Map replacement invalidates even when its local revision matches.
        let mut replaced = expected.clone();
        replaced.invalidate_navigation_terrain();
        assert!(!replaced.can_update_ground_footprints(&terrain));
        same_grid(&expected, &replaced);
    }
}
