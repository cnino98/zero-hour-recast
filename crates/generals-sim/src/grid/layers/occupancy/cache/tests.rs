use super::*;
use crate::grid::Cell;
use std::cell::Cell as Counter;

#[test]
fn footprints_keep_requested_layers_zero_sparse_pages_and_outside_fallback() {
    let grid = Grid::new(130, 70, []).unwrap();
    let cache = Footprints::new();
    let calls = Counter::new(0);
    for (layer, cell, value) in [
        (255, Cell { x: 129, y: 69 }, 7),
        (1, Cell { x: 0, y: 0 }, 0),
        (2, Cell { x: 0, y: 0 }, 4),
    ] {
        for _ in 0..3 {
            assert_eq!(
                cache.get_or_insert(&grid, LayerCell { cell, layer }, || {
                    calls.set(calls.get() + 1);
                    value
                }),
                value
            );
        }
    }
    assert_eq!(calls.get(), 3);
    assert_eq!(cache.layers.borrow().iter().flatten().flatten().count(), 3);
    let outside = LayerCell {
        cell: Cell { x: 130, y: 0 },
        layer: 255,
    };
    for value in [0, 7] {
        assert_eq!(cache.get_or_insert(&grid, outside, || value), value);
    }
    let fresh = Footprints::new();
    assert_eq!(fresh.get_or_insert(&grid, outside, || 2), 2);
    assert!(fresh.layers.borrow().is_empty());
}
