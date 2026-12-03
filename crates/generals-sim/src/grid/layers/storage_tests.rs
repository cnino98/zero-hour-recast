//! Source getCell/INFO regression and optional complete old/new storage receipt.
//! SH Core AIPathfind.cpp:1129-1204, 1369-1415, 5994-6042; AIPathfind.h:456-474.
use super::*;
use crate::terrain::{BridgeGeometry, TerrainMap};
use std::fmt::Write;

fn node(x: u16, y: u16, layer: u8) -> LayerCell {
    LayerCell {
        cell: Cell { x, y },
        layer,
    }
}

fn query(start: LayerCell, goal: LayerCell) -> LayerQuery {
    LayerQuery {
        start,
        goal,
        radius: 0,
        centered: true,
        closest_cost: None,
    }
}

fn bridge(destroyed: bool) -> (Grid, u8) {
    let water = (0..32).flat_map(|y| (20..28).map(move |x| Cell { x, y }));
    let mut terrain = TerrainMap::classify(48, 32, [], water).unwrap();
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
    terrain.set_bridge_destroyed(layer, destroyed).unwrap();
    (
        Grid::new(48, 32, terrain.blocked_ground_cells())
            .unwrap()
            .with_bridge_layers(&terrain),
        layer,
    )
}

fn coordinates(node: LayerCell) -> [u16; 3] {
    [node.cell.x, node.cell.y, u16::from(node.layer)]
}

fn record(receipt: &mut String, name: &str, result: &SearchResult) {
    writeln!(receipt, "{name} cells={}", result.cells).unwrap();
    if let Some(route) = &result.route {
        writeln!(
            receipt,
            "route blocked={} optimization_blocked={} endpoint={:?} quick={:?}",
            route.blocked_by_ally,
            route.optimization_blocked,
            route.exact_endpoint.map(|p| p.map(f32::to_bits)),
            route.quick_start.map(|p| p.map(f32::to_bits))
        )
        .unwrap();
        for (name, nodes) in [
            ("raw", route.raw.iter().collect::<Vec<_>>()),
            ("optimized", route.optimized.iter().collect()),
        ] {
            writeln!(receipt, "{name} {}", nodes.len()).unwrap();
            for node in nodes {
                writeln!(receipt, "{:?}", coordinates(*node)).unwrap();
            }
        }
        writeln!(receipt, "flags {}", route.raw_flags.len()).unwrap();
        for flags in &route.raw_flags {
            writeln!(
                receipt,
                "{} {} {}",
                flags.cliff, flags.pinched, flags.blocked_by_ally
            )
            .unwrap();
        }
    } else {
        writeln!(receipt, "no route").unwrap();
    }
    for (name, infos) in [
        ("cleanup", &result.info_cleanup),
        ("retained", &result.retained_infos),
    ] {
        writeln!(receipt, "{name} {}", infos.len()).unwrap();
        for (key, info) in infos {
            writeln!(
                receipt,
                "{:?} {:?} {} {}",
                coordinates(*key),
                coordinates(info.coordinate),
                info.cost,
                info.total
            )
            .unwrap();
        }
    }
}

fn ordinary_and_bridge_paths(receipt: &mut String) {
    let obstacles = (0..32).filter(|y| *y != 10).map(|y| Cell { x: 24, y });
    let grid = Grid::new(48, 32, obstacles).unwrap();
    let query = query(node(5, 12, 1), node(40, 12, 1));
    let result = grid.path_for_layers_counted(&query, &BTreeMap::new(), &BTreeMap::new());
    let route = result.route.as_ref().unwrap();
    assert!(route.raw.first() == Some(&query.start));
    assert!(route.raw.last() == Some(&query.goal));
    assert!(route.raw.iter().any(|p| p.cell == Cell { x: 24, y: 10 }));
    assert!(result.cells > 0);
    record(receipt, "ground detour", &result);
    for destroyed in [false, true] {
        let (grid, layer) = bridge(destroyed);
        let result = grid.path_for_layers_counted(&query, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(result.route.is_some(), !destroyed);
        if let Some(route) = &result.route {
            assert!(route.raw.first() == Some(&query.start));
            assert!(route.raw.last() == Some(&query.goal));
            assert!(route.raw.iter().any(|p| p.layer == layer));
            assert!(route.optimized.iter().any(|p| p.layer == layer));
        }
        assert!(result.cells > 0);
        record(
            receipt,
            if destroyed {
                "destroyed bridge"
            } else {
                "live bridge"
            },
            &result,
        );
    }
}

fn exhausted_searches(receipt: &mut String) {
    let grid = Grid::new(260, 260, (0..260).map(|y| Cell { x: 230, y })).unwrap();
    let query = query(node(10, 10, 1), node(250, 250, 1));
    for available in [0, 1, 2, 17, crate::grid::CELL_INFO_CAPACITY] {
        let mut context = RouteUnits::new();
        context.info_available = available;
        let units = BTreeMap::from([(1, context)]);
        let result = grid.path_for_layers_counted(&query, &units, &BTreeMap::new());
        assert!(result.route.is_none());
        assert_eq!(result.info_cleanup.len(), available);
        assert_eq!(result.cells, available.saturating_sub(1));
        assert!(result.retained_infos.is_empty());
        let visited = &result.info_cleanup[..available.saturating_sub(1)];
        assert!(visited.windows(2).all(|p| p[0].0 < p[1].0));
        if available > 0 {
            assert!(
                result
                    .info_cleanup
                    .last()
                    .is_some_and(|(key, _)| *key == query.goal)
            );
        }
        record(
            receipt,
            &format!("unreachable available={available}"),
            &result,
        );
    }
}

fn shifted_and_retained_infos(receipt: &mut String) {
    let (grid, layer) = bridge(false);
    let raw: Vec<_> = (12..=30).map(|x| node(x, 12, layer)).collect();
    let start = node(14, 13, layer);
    let indexed_start = node(14, 12, layer);
    let result = grid.patch_layers_counted(
        &patch::LayerPatch {
            start,
            indexed_start,
            position: [145.0, 135.0],
            radius: 0,
            centered: true,
            raw: &raw,
            blocked: true,
        },
        &BTreeMap::new(),
    );
    assert!(
        result
            .route
            .as_ref()
            .is_some_and(|route| route.raw.last() == raw.last())
    );
    assert!(
        result
            .info_cleanup
            .iter()
            .any(|(key, info)| *key == start && info.coordinate == indexed_start)
    );
    record(receipt, "shifted bridge patch", &result);
    let unavailable = BTreeSet::new();
    let attack = crate::grid::search::attack::Attack {
        from: [145.0, 125.0, 20.0],
        target: [10005.0, 10005.0],
        range_targets: None,
        radius: 0,
        centered: true,
        weapon_range: [0.0, 40.0],
        geometry_radius: 0.0,
        distance: 40.0,
        vehicle: false,
        unavailable: &unavailable,
    };
    let result = grid.attack_search_layers_counted(
        &attack,
        &query(node(14, 12, layer), node(1000, 1000, 1)),
        &BTreeMap::new(),
        &BTreeMap::new(),
        |_| true,
    );
    assert!(result.route.is_none());
    assert_eq!(result.cells, 0);
    assert!(result.info_cleanup.is_empty());
    assert_eq!(result.retained_infos.len(), 1);
    record(receipt, "out of bounds attack retains start INFO", &result);
}

#[test]
fn layered_search_preserves_paths_costs_cleanup_and_native_info_limits() {
    let mut receipt = String::new();
    ordinary_and_bridge_paths(&mut receipt);
    exhausted_searches(&mut receipt);
    shifted_and_retained_infos(&mut receipt);
    shifted_goal_neighbor_receipt(&mut receipt);
    // Root can byte-compare complete receipts from the prior ordered map and
    // indexed storage. Normal tests require no path, files or installed assets.
    if let Some(path) = std::env::var_os("GENERALS_LAYER_SEARCH_RECEIPT") {
        std::fs::write(path, receipt).expect("write explicitly requested layered search receipt");
    }
}

fn shifted_goal_neighbor_receipt(receipt: &mut String) {
    let grid = Grid::new(16, 16, []).unwrap();
    let start = node(4, 4, 1);
    let goal = node(10, 4, 1);
    let shifted_goal = node(8, 6, 1);
    let shifted_neighbor = node(5, 5, 1);
    let records = Arc::new(BTreeMap::from([
        (goal, crate::grid::CellInfo::new(shifted_goal)),
        (node(5, 4, 1), crate::grid::CellInfo::new(shifted_neighbor)),
        // Same XY on another layer must not supply the heuristic coordinate.
        (node(10, 4, 2), crate::grid::CellInfo::new(node(1, 1, 2))),
    ]));
    for shared in [false, true] {
        let mut context = RouteUnits::new();
        if shared {
            context.shared_info = Some((1, Arc::clone(&records)));
        } else {
            for (&key, &info) in records.iter().filter(|(key, _)| key.layer == 1) {
                context.info_cells.insert(key.cell);
                context.info_records.insert(key.cell, info);
            }
        }
        let units = BTreeMap::from([(1, context)]);
        let mut search = Search::new(&grid, &query(start, goal), &units, false, true).unwrap();
        assert!(search.insert(start, None, 0, 0));
        let Reverse((total, insertion, first)) = search.open.pop().unwrap();
        assert_eq!((total, insertion), (0, 1));
        assert!(first == start);
        assert_eq!(search.expand_neighbors(start), 7);
        // Source delta order + stored INFO coordinates, not lookup-key XY.
        for (key, expected_coordinate, cost, total, insertion) in [
            (node(5, 4, 1), shifted_neighbor, 14, 49, 2),
            (node(4, 5, 1), node(4, 5, 1), 10, 55, 3),
            (node(3, 4, 1), node(3, 4, 1), 10, 70, 4),
            (node(4, 3, 1), node(4, 3, 1), 10, 65, 5),
            (node(5, 5, 1), node(5, 5, 1), 14, 49, 6),
            (node(3, 5, 1), node(3, 5, 1), 14, 69, 7),
            (node(3, 3, 1), node(3, 3, 1), 14, 79, 8),
            (node(5, 3, 1), node(5, 3, 1), 14, 59, 9),
        ] {
            let record = search.nodes.get(key).unwrap();
            assert!(record.coordinate == expected_coordinate);
            assert!(record.parent == Some(start));
            assert_eq!(
                (record.cost, record.total, record.insertion),
                (cost, total, insertion)
            );
        }
        let mut open = search.open.clone();
        let mut order = Vec::new();
        while let Some(Reverse((total, sequence, key))) = open.pop() {
            order.push((coordinates(key), total, sequence));
        }
        assert_eq!(
            order,
            [
                ([5, 4, 1], 49, 2),
                ([5, 5, 1], 49, 6),
                ([4, 5, 1], 55, 3),
                ([5, 3, 1], 59, 9),
                ([4, 3, 1], 65, 5),
                ([3, 5, 1], 69, 7),
                ([3, 4, 1], 70, 4),
                ([3, 3, 1], 79, 8),
            ]
        );
        let result = search.result(Some(node(5, 4, 1)), false);
        assert!(result.route.as_ref().unwrap().raw == [start, shifted_neighbor]);
        record(
            receipt,
            if shared {
                "shared shifted goal"
            } else {
                "owned shifted goal"
            },
            &result,
        );
        // Reopening an inserted goal keeps its retained coordinate and source sequence.
        assert!(search.insert(goal, Some(start), 80, 10));
        assert!(search.insert(goal, Some(node(5, 4, 1)), 70, 5));
        let stored = search.nodes.get(goal).unwrap();
        assert!(stored.coordinate == shifted_goal);
        assert_eq!((stored.cost, stored.total, stored.insertion), (70, 75, 11));
        record(
            receipt,
            "reopened shifted goal",
            &search.result(Some(goal), false),
        );
    }
}

#[test]
fn line_predicates_preserve_collected_callback_order_and_clipping() {
    let mut grid = Grid::new(7, 7, []).unwrap();
    let pinched = Cell { x: 1, y: 2 };
    Arc::make_mut(&mut grid.pinched).insert(pinched);
    for (from, to) in [
        (node(1, 1, 1), node(1, 1, 1)),
        (node(6, 6, 1), node(6, 6, 1)),
        (node(1, 1, 1), node(5, 4, 1)),
        (node(5, 4, 1), node(1, 1, 1)),
        (node(5, 5, 1), node(9, 9, 1)),
        (node(9, 9, 1), node(1, 1, 1)),
        // Missing upper layers use the same native ground fallback.
        (node(1, 1, 255), node(5, 4, 255)),
    ] {
        let old_line = crate::grid::search::line_cells(&grid, from.cell, to.cell);
        assert_eq!(grid.unpinched_line(from, to), !old_line.contains(&pinched));
        for rejected in [None, Some(Cell { x: 1, y: 2 }), Some(Cell { x: 4, y: 3 })] {
            let mut expected_calls = Vec::new();
            let expected = old_line.iter().all(|&cell| {
                expected_calls.push(node(cell.x, cell.y, 1));
                Some(cell) != rejected
            });
            let mut calls = Vec::new();
            let actual = grid.layer_line_passable(from, to, 0, true, |cell| {
                calls.push(cell);
                Some(cell.cell) == rejected
            });
            assert_eq!(actual, expected);
            assert!(calls == expected_calls);
        }
    }
    assert!(
        !grid.layer_line_passable(node(1, 1, 1), node(2, 2, 2), 0, true, |_| {
            panic!("different layers must reject before the callback")
        })
    );
}
