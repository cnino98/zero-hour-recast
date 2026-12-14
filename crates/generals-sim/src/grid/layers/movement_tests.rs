//! Native examineCellsCallback/checkForMovement use the predecessor's layer
//! for every footprint cell, including a destination that falls back to ground.
use super::*;
use crate::terrain::{BridgeGeometry, TerrainMap};

fn endpoint() -> (Grid, LayerCell, LayerCell) {
    let mut terrain = TerrainMap::classify(48, 32, [], []).unwrap();
    let layer = terrain
        .add_bridge(
            BridgeGeometry {
                from: [120.0, 120.0, 20.0],
                to: [360.0, 120.0, 20.0],
                corners: [
                    [120.0, 80.0, 20.0],
                    [120.0, 160.0, 20.0],
                    [360.0, 80.0, 20.0],
                    [360.0, 160.0, 20.0],
                ],
            },
            |_| 0.0,
        )
        .unwrap();
    let grid = Grid::new(48, 32, []).unwrap().with_bridge_layers(&terrain);
    let from = (1..46)
        .rev()
        .map(|x| LayerCell {
            cell: Cell { x, y: 12 },
            layer,
        })
        .find(|&node| grid.resolve_layer(node) == node && !grid.layer_blocked(node))
        .unwrap();
    let to = grid.resolve_layer(LayerCell {
        cell: Cell {
            x: from.cell.x + 1,
            y: 12,
        },
        layer,
    });
    assert_eq!(to.layer, 1);
    assert!(!grid.layer_blocked(to));
    assert!(!grid.pinched.contains(to.cell));
    assert!(grid.layer_movement_bounds(to, 1, true));
    (grid, from, to)
}

fn query(start: LayerCell, goal: LayerCell, radius: i32) -> LayerQuery {
    LayerQuery {
        start,
        goal,
        radius,
        centered: true,
        closest_cost: None,
    }
}

fn claims(layer: u8, claimant: LayerCell, enemy: bool) -> BTreeMap<u8, RouteUnits<'static>> {
    let mut ground = RouteUnits::new();
    let mut upper = RouteUnits::new();
    let units = if claimant.layer == 1 {
        &mut ground
    } else {
        &mut upper
    };
    if enemy {
        units.fixed_enemies.insert(claimant.cell);
    } else {
        units.fixed_allies.insert(claimant.cell);
    }
    BTreeMap::from([(1, ground), (layer, upper)])
}

// Independent native getCell(requested layer, each footprint XY) policy.
fn native_fixed(
    grid: &Grid,
    units: &BTreeMap<u8, RouteUnits<'_>>,
    from: LayerCell,
    to: LayerCell,
    radius: i32,
) -> bool {
    for x in to.cell.x - u16::try_from(radius).unwrap()..=to.cell.x + u16::try_from(radius).unwrap()
    {
        for y in
            to.cell.y - u16::try_from(radius).unwrap()..=to.cell.y + u16::try_from(radius).unwrap()
        {
            let cell = Cell { x, y };
            let layer = if from.layer > 1 && grid.layers[&from.layer].cells.contains(&cell) {
                from.layer
            } else {
                1
            };
            if units.get(&layer).is_some_and(|units| {
                units.fixed_allies.contains(&cell) || units.fixed_enemies.contains(&cell)
            }) {
                return true;
            }
        }
    }
    false
}

#[test]
fn line_exit_checks_deck_claims_instead_of_ground_beneath_the_footprint() {
    let (grid, from, to) = endpoint();
    let claim = Cell {
        x: from.cell.x,
        y: from.cell.y + 1,
    };
    assert_eq!(
        grid.resolve_layer(LayerCell {
            cell: claim,
            layer: from.layer
        })
        .layer,
        from.layer
    );
    for claimant_layer in [1, from.layer] {
        for enemy in [false, true] {
            for radius in [0, 1] {
                let units = claims(
                    from.layer,
                    LayerCell {
                        cell: claim,
                        layer: claimant_layer,
                    },
                    enemy,
                );
                let blocked = native_fixed(&grid, &units, from, to, radius);
                assert_eq!(blocked, radius == 1 && claimant_layer == from.layer);
                let mut search =
                    Search::new(&grid, &query(from, to, radius), &units, false, true).unwrap();
                assert!(search.insert(from, None, 0, 10));
                search.expand_line(from);
                assert_eq!(
                    search.nodes.contains_key(to),
                    !blocked,
                    "claim layer {claimant_layer}, enemy {enemy}, radius {radius}"
                );
                // The goal INFO was reserved even when native admission aborts.
                assert_eq!(search.allocated, 2);
                assert_eq!(search.info_cleanup().len(), 2);
                if !blocked {
                    assert_eq!(search.nodes[&to].cost, 5);
                    assert!(search.nodes[&to].parent == Some(from));
                    assert!(search.route(to).raw == [from, to]);
                }
            }
        }
    }
}

#[test]
fn neighboring_exit_uses_parent_layer_for_fixed_cost_and_enemy_admission() {
    let (grid, from, to) = endpoint();
    for claimant_layer in [1, from.layer] {
        for enemy in [false, true] {
            let claim = LayerCell {
                cell: Cell {
                    x: from.cell.x,
                    y: from.cell.y + 1,
                },
                layer: claimant_layer,
            };
            let units = claims(from.layer, claim, enemy);
            let blocked = native_fixed(&grid, &units, from, to, 1);
            let mut search = Search::new(&grid, &query(from, to, 1), &units, false, true).unwrap();
            assert!(search.insert(from, None, 0, 10));
            search.expand_neighbors(from);
            assert_eq!(search.nodes.contains_key(to), !(enemy && blocked));
            if let Some(node) = search.nodes.get(to) {
                assert_eq!(node.cost, if blocked { 52 } else { 10 });
                assert!(node.parent == Some(from));
            }
        }
    }
}

#[test]
fn line_same_layer_controls_and_existing_info_keep_native_allocation_order() {
    let (grid, endpoint, _) = endpoint();
    for layer in [1, endpoint.layer] {
        let from = LayerCell {
            cell: Cell { x: 20, y: 12 },
            layer,
        };
        let to = LayerCell {
            cell: Cell { x: 21, y: 12 },
            layer,
        };
        for enemy in [false, true] {
            let units = claims(endpoint.layer, to, enemy);
            assert!(native_fixed(&grid, &units, from, to, 0));
            let mut search = Search::new(&grid, &query(from, to, 0), &units, false, true).unwrap();
            assert!(search.insert(from, None, 0, 10));
            search.expand_line(from);
            assert!(!search.nodes.contains_key(to));
        }
        let mut context = RouteUnits::new();
        context.info_cells.insert(to.cell);
        context
            .info_records
            .insert(to.cell, super::super::CellInfo::new(to));
        context.info_available = 1;
        let units = BTreeMap::from([(layer, context)]);
        let mut search = Search::new(&grid, &query(from, to, 0), &units, false, true).unwrap();
        assert!(search.insert(from, None, 0, 10));
        assert!(search.insert(to, Some(from), 3, 0));
        let before = (search.allocated, search.sequence, search.listed);
        search.expand_line(from);
        assert_eq!((search.allocated, search.sequence, search.listed), before);
        assert_eq!(search.nodes[&to].cost, 3);
        assert!(search.nodes[&to].coordinate == to);
        assert_eq!(search.info_cleanup().len(), 2);
    }
}

#[test]
fn ordinary_and_closest_clear_routes_preserve_paths_and_info_costs() {
    let (grid, endpoint, _) = endpoint();
    for layer in [1, endpoint.layer] {
        let start = LayerCell {
            cell: Cell { x: 20, y: 12 },
            layer,
        };
        let goal = LayerCell {
            cell: Cell { x: 24, y: 12 },
            layer,
        };
        let units = BTreeMap::new();
        let ordinary =
            grid.path_for_layers_counted(&query(start, goal, 0), &units, &BTreeMap::new());
        let closest = grid.path_for_layers_counted(
            &LayerQuery {
                closest_cost: Some(0.0),
                ..query(start, goal, 0)
            },
            &units,
            &BTreeMap::new(),
        );
        assert!(ordinary.route.as_ref().unwrap().raw == closest.route.as_ref().unwrap().raw);
        assert!(
            ordinary.route.as_ref().unwrap().optimized == closest.route.as_ref().unwrap().optimized
        );
        assert_eq!(ordinary.cells, closest.cells);
        let records = |result: SearchResult| {
            result
                .info_cleanup
                .into_iter()
                .map(|(key, info)| {
                    (
                        [key.cell.x, key.cell.y, u16::from(key.layer)],
                        [info.coordinate.cell.x, info.coordinate.cell.y],
                        info.cost,
                        info.total,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(records(ordinary), records(closest));
    }
}
