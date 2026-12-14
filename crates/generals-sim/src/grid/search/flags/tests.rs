use super::super::{Cell, Search};
use super::*;

#[test]
fn indexed_flags_preserve_overlapping_native_classes_and_footprints() {
    let grid = Grid::new(8, 7, [Cell { x: 1, y: 1 }])
        .unwrap()
        .with_obstacles([Cell { x: 5, y: 4 }]);
    let mut units = RouteUnits::new();
    units
        .fixed_allies
        .extend([Cell { x: 2, y: 3 }, Cell { x: 4, y: 4 }]);
    units
        .moving_allies
        .extend([Cell { x: 2, y: 3 }, Cell { x: 3, y: 3 }]);
    units.fixed_enemies.insert(Cell { x: 4, y: 3 });
    units.goal_flags.insert(Cell { x: 2, y: 3 });
    units.transient_allies.insert(Cell { x: 5, y: 3 });
    units.transient_enemies.insert(Cell { x: 3, y: 4 });
    units
        .info_cells
        .extend([Cell { x: 2, y: 3 }, Cell { x: 9, y: 9 }]);
    for radius in 0..=2 {
        for centered in [false, true] {
            let search = Search::new(
                &grid,
                &units,
                Cell { x: 0, y: 0 },
                Cell { x: 7, y: 6 },
                radius,
                centered,
                false,
            );
            for x in 0..grid.width {
                for y in 0..grid.height {
                    let cell = Cell { x, y };
                    assert_eq!(search.has(cell, BLOCKED), grid.is_blocked(cell));
                    assert_eq!(search.has(cell, OBSTACLE), grid.obstacles.contains(cell));
                    assert_eq!(search.has(cell, INFO), units.info_cells.contains(&cell));
                    let inside = |candidate: &Cell| {
                        let above = radius + i32::from(centered);
                        (i32::from(x) - radius..i32::from(x) + above)
                            .contains(&i32::from(candidate.x))
                            && (i32::from(y) - radius..i32::from(y) + above)
                                .contains(&i32::from(candidate.y))
                    };
                    let occupied = search.occupied(cell);
                    assert_eq!(occupied.fixed, units.fixed_allies.iter().any(inside));
                    assert_eq!(occupied.moving, units.moving_allies.iter().any(inside));
                    assert_eq!(occupied.enemy, units.fixed_enemies.iter().any(inside));
                    assert_eq!(
                        search.goal_occupied(cell, radius, centered),
                        units.goal_flags.iter().any(inside)
                    );
                    assert_eq!(
                        search.transient_occupied(cell),
                        units
                            .transient_allies
                            .union(&units.transient_enemies)
                            .any(inside)
                    );
                }
            }
        }
    }
}

fn old_dense(grid: &Grid, units: &RouteUnits<'_>) -> Vec<u8> {
    let width = usize::from(grid.width);
    let mut flags = vec![0; width * usize::from(grid.height)];
    for (cells, mask) in [
        (grid.blocked.as_ref(), BLOCKED),
        (grid.obstacles.as_ref(), OBSTACLE),
    ] {
        for cell in cells.iter() {
            flags[usize::from(cell.y) * width + usize::from(cell.x)] |= mask;
        }
    }
    for (cells, mask) in [
        (&units.fixed_allies, FIXED),
        (&units.moving_allies, MOVING),
        (&units.fixed_enemies, ENEMY),
        (&units.goal_flags, GOAL),
        (&units.transient_allies, TRANSIENT),
        (&units.transient_enemies, TRANSIENT),
    ] {
        for &cell in cells {
            if grid.contains(cell) {
                flags[usize::from(cell.y) * width + usize::from(cell.x)] |= mask;
            }
        }
    }
    for cell in units.retained_cells() {
        if grid.contains(cell) {
            flags[usize::from(cell.y) * width + usize::from(cell.x)] |= INFO;
        }
    }
    for cell in grid.obstacles.iter() {
        if grid.contains(cell) {
            let index = usize::from(cell.y) * width + usize::from(cell.x);
            if grid.is_blocked(cell) {
                flags[index] |= BLOCKED;
            } else {
                flags[index] &= !BLOCKED;
            }
        }
    }
    flags
}

#[test]
fn queried_flags_match_old_dense_masks_including_ignored_and_outside_claims() {
    use crate::grid::LayerCell;
    let cells: Vec<_> = (0..9)
        .flat_map(|y| (0..33).map(move |x| Cell { x, y }))
        .collect();
    let index = |cell: Cell| usize::from(cell.y) * 33 + usize::from(cell.x);
    let blocked = cells
        .iter()
        .copied()
        .filter(|&cell| index(cell) & usize::from(BLOCKED) != 0);
    let obstacles = cells
        .iter()
        .copied()
        .filter(|&cell| index(cell) & usize::from(OBSTACLE) != 0);
    let mut grid = Grid::new(33, 9, blocked).unwrap().with_obstacles(obstacles);
    // Retain the former producer's subtle blocked-only/ignored distinction.
    for x in [1, 2, 3] {
        grid.ignored_obstacles.insert(LayerCell {
            cell: Cell { x, y: 0 },
            layer: 1,
        });
    }
    let mut units = RouteUnits::new();
    for (claimed, mask) in [
        (&mut units.fixed_allies, FIXED),
        (&mut units.moving_allies, MOVING),
        (&mut units.fixed_enemies, ENEMY),
        (&mut units.goal_flags, GOAL),
        (&mut units.transient_allies, TRANSIENT),
        (&mut units.transient_enemies, TRANSIENT),
        (&mut units.info_cells, INFO),
    ] {
        claimed.extend(
            cells
                .iter()
                .copied()
                .filter(|&cell| index(cell) & usize::from(mask) != 0),
        );
        claimed.insert(Cell {
            x: u16::MAX,
            y: u16::MAX,
        });
    }
    let expected = old_dense(&grid, &units);
    let flags = Flags::new(&grid, &units);
    for cell in cells.iter().rev().copied().chain(cells.iter().copied()) {
        assert_eq!(
            flags.at(cell),
            expected[index(cell)],
            "cell={},{}",
            cell.x,
            cell.y
        );
    }
    assert_ne!(flags.at(Cell { x: 1, y: 0 }) & BLOCKED, 0);
    assert_eq!(flags.at(Cell { x: 2, y: 0 }) & BLOCKED, 0);
    assert_eq!(flags.at(Cell { x: 3, y: 0 }) & BLOCKED, 0);
}

#[test]
fn empty_repeated_and_far_partial_page_queries_allocate_only_touched_pages() {
    let grid = Grid::new(513, 3, []).unwrap();
    let units = RouteUnits::new();
    let flags = Flags::new(&grid, &units);
    assert!(flags.pages.borrow().is_empty());
    for index in [1538, 0, 63, 64, 1538, 0] {
        let cell = Cell {
            x: u16::try_from(index % 513).unwrap(),
            y: u16::try_from(index / 513).unwrap(),
        };
        assert_eq!(flags.at(cell), 0);
    }
    let pages = flags.pages.borrow();
    assert_eq!(pages.iter().flatten().count(), 3);
    assert_eq!(
        pages
            .iter()
            .flatten()
            .flat_map(|page| page.iter())
            .flatten()
            .count(),
        4
    );
    assert_eq!(pages[0].as_ref().unwrap()[0], Some(0));
}

#[test]
fn new_query_sees_evicted_claim_info_and_prior_snapshot_keeps_original_coordinates() {
    use crate::grid::{CellInfo, LayerCell};
    use std::{collections::BTreeMap, sync::Arc};
    let grid = Grid::new(130, 2, []).unwrap();
    let cell = Cell { x: 63, y: 0 };
    let node = LayerCell { cell, layer: 1 };
    let shifted = LayerCell {
        cell: Cell { x: 12, y: 1 },
        layer: 1,
    };
    let upper = LayerCell { cell, layer: 2 };
    let mut published = Arc::new(BTreeMap::from([
        (node, CellInfo::new(shifted)),
        (upper, CellInfo::new(upper)),
    ]));
    let mut prior = RouteUnits::new();
    prior.shared_info = Some((1, Arc::clone(&published)));
    prior.fixed_allies.insert(cell);
    let old = Flags::new(&grid, &prior);
    assert_eq!(old.at(cell), INFO | FIXED);
    assert!(prior.info_record(cell).unwrap().coordinate == shifted);
    // Removing the final owner releases this ground INFO but retains layer2.
    Arc::make_mut(&mut published).remove(&node);
    let mut current = RouteUnits::new();
    current.shared_info = Some((1, Arc::clone(&published)));
    current.info_cells.insert(cell); // Owned fallback is ignored by shared INFO.
    current.info_records.insert(cell, CellInfo::new(node));
    let flags = Flags::new(&grid, &current);
    let expected = old_dense(&grid, &current);
    assert_eq!(flags.at(cell), expected[63]);
    assert_eq!(flags.at(cell), 0);
    assert_eq!(old.at(cell), INFO | FIXED);
    let mut upper_units = RouteUnits::new();
    upper_units.shared_info = Some((2, published));
    let flags = Flags::new(&grid, &upper_units);
    assert_eq!(flags.at(cell), INFO);
}
