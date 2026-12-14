//! Completed footprints for one immutable search and its fixed radius/centering.
use super::{Grid, LayerCell};
use crate::grid::QUERY_PAGE_SIZE;
use std::cell::RefCell;

type Page = Box<[Option<u8>; QUERY_PAGE_SIZE]>;

pub(in crate::grid::layers) struct Footprints {
    layers: RefCell<Vec<Vec<Option<Page>>>>,
}

impl Footprints {
    pub(in crate::grid::layers) const fn new() -> Self {
        Self {
            layers: RefCell::new(Vec::new()),
        }
    }

    pub(in crate::grid::layers) fn get_or_insert(
        &self,
        grid: &Grid,
        node: LayerCell,
        compute: impl FnOnce() -> u8,
    ) -> u8 {
        // Keep the requested layer: a footprint can cross deck/ground edges.
        // Outside centers can still overlap the map and keep the old traversal.
        if !grid.contains(node.cell) {
            return compute();
        }
        let index = grid.source_index(node.cell);
        let layer = usize::from(node.layer);
        let page_index = index / QUERY_PAGE_SIZE;
        let offset = index % QUERY_PAGE_SIZE;
        let cached = self
            .layers
            .borrow()
            .get(layer)
            .and_then(|pages| pages.get(page_index))
            .and_then(Option::as_ref)
            .and_then(|page| page[offset]);
        if let Some(flags) = cached {
            return flags;
        }
        // Release the read before computing, then publish only the complete mask.
        let flags = compute();
        let mut layers = self.layers.borrow_mut();
        if layers.len() <= layer {
            layers.resize_with(layer + 1, Vec::new);
        }
        let pages = &mut layers[layer];
        if pages.len() <= page_index {
            pages.resize_with(page_index + 1, || None);
        }
        let page = pages[page_index].get_or_insert_with(|| Box::new([None; QUERY_PAGE_SIZE]));
        page[offset] = Some(flags);
        flags
    }
}

#[cfg(test)]
mod tests {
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
}
