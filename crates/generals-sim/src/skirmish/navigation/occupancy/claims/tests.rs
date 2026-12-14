use super::{Claims, QUERY_PAGE_SIZE};
use crate::grid::{Cell, LayerCell};
use crate::skirmish::occupancy::Occupancy;
use crate::skirmish::{Kind, tests::game};

fn assert_maps(occupancy: &Occupancy) {
    for (&node, &owner) in &occupancy.positions {
        assert_eq!(occupancy.claims.at(node)[0], Some(owner));
    }
    for (&node, &owner) in &occupancy.goals {
        assert_eq!(occupancy.claims.at(node)[1], Some(owner));
    }
    for (layer, rows) in occupancy.claims.layers.iter().enumerate() {
        for (y, row) in rows.iter().enumerate() {
            for (page_index, page) in row.iter().enumerate() {
                if let Some(page) = page {
                    for (offset, &owners) in page.iter().enumerate() {
                        let node = LayerCell {
                            cell: Cell {
                                x: u16::try_from(page_index * QUERY_PAGE_SIZE + offset).unwrap(),
                                y: u16::try_from(y).unwrap(),
                            },
                            layer: u8::try_from(layer).unwrap(),
                        };
                        assert_eq!(
                            owners,
                            [
                                occupancy.positions.get(&node).copied(),
                                occupancy.goals.get(&node).copied(),
                            ]
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn sparse_owner_pages_keep_coordinates_layers_and_empty_reads_independent() {
    let mut claims = Claims::new();
    let nodes = [
        LayerCell {
            cell: Cell { x: 63, y: 0 },
            layer: 1,
        },
        LayerCell {
            cell: Cell { x: 64, y: 0 },
            layer: 1,
        },
        LayerCell {
            cell: Cell { x: 63, y: 1 },
            layer: 1,
        },
        LayerCell {
            cell: Cell { x: 63, y: 0 },
            layer: 2,
        },
    ];
    let outside = LayerCell {
        cell: Cell {
            x: u16::MAX,
            y: u16::MAX,
        },
        layer: u8::MAX,
    };
    assert_eq!(claims.at(outside), [None; 2]);
    claims.set(outside, [None; 2]);
    assert!(claims.layers.is_empty());
    for (id, node) in nodes.into_iter().enumerate() {
        claims.set(node, [Some(id), Some(id + 10)]);
    }
    for (id, node) in nodes.into_iter().enumerate() {
        assert_eq!(claims.at(node), [Some(id), Some(id + 10)]);
    }
    claims.set(nodes[0], [None, Some(20)]);
    claims.set(nodes[1], [Some(30), None]);
    assert_eq!(claims.at(nodes[0]), [None, Some(20)]);
    assert_eq!(claims.at(nodes[1]), [Some(30), None]);
    assert_eq!(claims.at(outside), [None; 2]);
    assert_eq!(
        claims.layers.iter().flatten().flatten().flatten().count(),
        4
    );
    claims.clear();
    assert!(claims.layers.is_empty());
    for node in nodes {
        assert_eq!(claims.at(node), [None; 2]);
    }
}

#[test]
fn live_owner_replacement_wrong_owner_removal_destruction_and_reset_keep_index_exact() {
    let mut game = game();
    let tank = game.type_for(0, Kind::Tank).unwrap();
    let first = game.spawn(tank, 0, [105.0, 445.0], true);
    let second = game.spawn(tank, 0, [205.0, 445.0], true);
    game.refresh_occupancy();
    let node = LayerCell {
        cell: game.movement_cell(first, [105.0, 445.0]).unwrap(),
        layer: 1,
    };
    assert_eq!(game.occupancy.claims.at(node), [Some(first); 2]);
    assert_maps(&game.occupancy);

    // setPosUnit cannot replace a fixed occupant, but setGoalUnit can replace
    // its goal. The next crossing can then claim the now-transient position.
    game.set_object_position(second, [105.0, 445.0, 0.0]);
    assert_eq!(game.occupancy.claims.at(node), [Some(first); 2]);
    assert_maps(&game.occupancy);
    game.set_object_position(second, [205.0, 445.0, 0.0]);
    game.reserve_goal(second, [105.0, 445.0]);
    assert_eq!(game.occupancy.claims.at(node), [Some(first), Some(second)]);
    assert_maps(&game.occupancy);
    game.set_object_position(second, [105.0, 445.0, 0.0]);
    assert_eq!(game.occupancy.claims.at(node), [Some(second); 2]);
    game.remove_goal(first);
    game.remove_position(first);
    assert_eq!(game.occupancy.claims.at(node), [Some(second); 2]);
    assert_maps(&game.occupancy);

    game.destroy_maintenance_object(second);
    game.process_update_destruction();
    assert_eq!(game.occupancy.claims.at(node), [None; 2]);
    assert_maps(&game.occupancy);
    game.clear_match_state();
    assert!(game.occupancy.claims.layers.is_empty());
    assert_maps(&game.occupancy);
}
