//! Indexed cell slots point to compact search records, matching native `getCell`
//! and the separate INFO pool. `Search` owns allocation limits and list ordering.
use super::{LayerCell, Node};

use crate::grid::QUERY_PAGE_SIZE;
const EMPTY: u32 = u32::MAX;
type Page = Box<[u32; QUERY_PAGE_SIZE]>;

pub(super) struct Pages {
    width: u16,
    height: u16,
    layers: Vec<Vec<Option<Page>>>,
    records: Vec<(LayerCell, Node)>,
}

impl Pages {
    pub(super) const fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            layers: Vec::new(),
            records: Vec::new(),
        }
    }

    fn index(&self, key: LayerCell) -> Option<usize> {
        if key.cell.x >= self.width || key.cell.y >= self.height {
            return None;
        }
        let cell = usize::from(key.cell.y) * usize::from(self.width) + usize::from(key.cell.x);
        let page = self
            .layers
            .get(usize::from(key.layer))?
            .get(cell / QUERY_PAGE_SIZE)?
            .as_ref()?;
        let index = page[cell % QUERY_PAGE_SIZE];
        (index != EMPTY).then(|| usize::try_from(index).expect("stored search index"))
    }

    pub(super) fn get(&self, key: LayerCell) -> Option<&Node> {
        self.index(key).map(|index| &self.records[index].1)
    }

    pub(super) fn get_mut(&mut self, key: LayerCell) -> Option<&mut Node> {
        let index = self.index(key)?;
        Some(&mut self.records[index].1)
    }

    pub(super) fn contains_key(&self, key: LayerCell) -> bool {
        self.index(key).is_some()
    }

    pub(super) fn insert(&mut self, key: LayerCell, node: Node) {
        assert!(key.cell.x < self.width && key.cell.y < self.height);
        let layer = usize::from(key.layer);
        if self.layers.len() <= layer {
            self.layers.resize_with(layer + 1, Vec::new);
        }
        let cell = usize::from(key.cell.y) * usize::from(self.width) + usize::from(key.cell.x);
        let pages = &mut self.layers[layer];
        if pages.len() <= cell / QUERY_PAGE_SIZE {
            pages.resize_with(cell / QUERY_PAGE_SIZE + 1, || None);
        }
        let page =
            pages[cell / QUERY_PAGE_SIZE].get_or_insert_with(|| Box::new([EMPTY; QUERY_PAGE_SIZE]));
        let index = &mut page[cell % QUERY_PAGE_SIZE];
        if *index == EMPTY {
            *index = u32::try_from(self.records.len()).expect("bounded search records");
            self.records.push((key, node));
        } else {
            self.records[usize::try_from(*index).expect("stored search index")].1 = node;
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (LayerCell, &Node)> {
        self.records.iter().map(|(key, node)| (*key, node))
    }
}

impl std::ops::Index<&LayerCell> for Pages {
    type Output = Node;

    fn index(&self, key: &LayerCell) -> &Self::Output {
        self.get(*key).expect("Search node was inserted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Cell;
    use std::collections::BTreeMap;

    #[test]
    fn sparse_layer_slots_preserve_reopening_and_shifted_info_coordinates() {
        let mut actual = Pages::new(400, 400);
        let mut expected = BTreeMap::new();
        let cells: [usize; 8] = [0, 63, 64, 399, 400, 79_999, 80_000, 159_999];
        for sequence in 0..32_u16 {
            for layer in [1, 2, 255] {
                for index in cells {
                    let key = LayerCell {
                        cell: Cell {
                            x: u16::try_from(index % 400).unwrap(),
                            y: u16::try_from(index / 400).unwrap(),
                        },
                        layer,
                    };
                    let node = || Node {
                        coordinate: key,
                        parent: (sequence != 0).then_some(LayerCell {
                            cell: Cell { x: 3, y: sequence },
                            layer,
                        }),
                        cost: 1000 - u32::from(sequence),
                        total: 2000 - u32::from(sequence),
                        insertion: u64::from(sequence),
                    };
                    actual.insert(key, node());
                    expected.insert(key, node());
                }
            }
        }
        let key = LayerCell {
            cell: Cell { x: 63, y: 0 },
            layer: 2,
        };
        actual.get_mut(key).unwrap().coordinate.cell = Cell { x: 5, y: 6 };
        expected.get_mut(&key).unwrap().coordinate.cell = Cell { x: 5, y: 6 };
        let fields = |node: &Node| {
            (
                node.coordinate,
                node.parent,
                node.cost,
                node.total,
                node.insertion,
            )
        };
        for layer in [0, 1, 2, 3, 254, 255] {
            for y in 0..=400 {
                for x in [0, 1, 5, 6, 63, 64, 399, 400] {
                    let key = LayerCell {
                        cell: Cell { x, y },
                        layer,
                    };
                    assert!(actual.get(key).map(fields) == expected.get(&key).map(fields));
                    assert_eq!(actual.contains_key(key), expected.contains_key(&key));
                }
            }
        }
        let mut ordered: Vec<_> = actual.iter().collect();
        ordered.sort_unstable_by_key(|(key, _)| *key);
        assert_eq!(ordered.len(), expected.len());
        for ((key, node), (expected_key, expected_node)) in ordered.into_iter().zip(&expected) {
            assert!(key == *expected_key);
            assert!(fields(node) == fields(expected_node));
        }
        assert_eq!(actual.records.len(), cells.len() * 3);
        assert_eq!(actual.layers.iter().flatten().flatten().count(), 6 * 3);
    }
}
