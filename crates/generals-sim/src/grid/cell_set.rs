//! Bounded membership for the native directly indexed ground-cell attributes.
//! Column-major iteration preserves the former `BTreeSet<Cell>` traversal order.

use super::Cell;

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct CellSet {
    width: u16,
    height: u16,
    words: Vec<u64>,
}

impl CellSet {
    pub(super) fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            words: vec![0; (usize::from(width) * usize::from(height)).div_ceil(u64::BITS as usize)],
        }
    }

    pub(super) fn from_cells(
        width: u16,
        height: u16,
        cells: impl IntoIterator<Item = Cell>,
    ) -> Self {
        let mut set = Self::new(width, height);
        set.extend(cells);
        set
    }

    fn index(&self, cell: Cell) -> Option<usize> {
        (cell.x < self.width && cell.y < self.height)
            .then_some(usize::from(cell.x) * usize::from(self.height) + usize::from(cell.y))
    }

    pub(super) fn contains(&self, cell: Cell) -> bool {
        self.index(cell).is_some_and(|index| {
            self.words[index / u64::BITS as usize] & (1_u64 << (index % u64::BITS as usize)) != 0
        })
    }

    pub(super) fn insert(&mut self, cell: Cell) {
        let index = self.index(cell).expect("ground membership inside grid");
        self.words[index / u64::BITS as usize] |= 1_u64 << (index % u64::BITS as usize);
    }

    pub(super) fn remove(&mut self, cell: Cell) {
        if let Some(index) = self.index(cell) {
            self.words[index / u64::BITS as usize] &= !(1_u64 << (index % u64::BITS as usize));
        }
    }

    pub(super) fn extend(&mut self, cells: impl IntoIterator<Item = Cell>) {
        for cell in cells {
            self.insert(cell);
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = Cell> + '_ {
        self.words
            .iter()
            .enumerate()
            .flat_map(move |(word_index, &word)| {
                let mut remaining = word;
                std::iter::from_fn(move || {
                    if remaining == 0 {
                        return None;
                    }
                    let bit = remaining.trailing_zeros() as usize;
                    remaining &= remaining - 1;
                    let index = word_index * u64::BITS as usize + bit;
                    Some(Cell {
                        x: u16::try_from(index / usize::from(self.height)).expect("ground cell X"),
                        y: u16::try_from(index % usize::from(self.height)).expect("ground cell Y"),
                    })
                })
            })
    }
}

impl CellSet {
    pub(super) fn validate_persistence(&self, width: u16, height: u16) -> bool {
        self.width == width
            && self.height == height
            && self.words.len()
                == (usize::from(width) * usize::from(height)).div_ceil(u64::BITS as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn indexed_ground_membership_preserves_mutations_order_and_snapshot_isolation() {
        for (width, height) in [(1, 1), (17, 9), (65, 3), (3, 65), (400, 400)] {
            let mut set = CellSet::new(width, height);
            let mut expected = BTreeSet::new();
            for x in 0..width {
                for y in 0..height {
                    if (u32::from(x) * 13 + u32::from(y) * 7) % 11 < 3 {
                        let cell = Cell { x, y };
                        set.insert(cell);
                        expected.insert(cell);
                    }
                }
            }
            let original = set.clone();
            let original_cells: Vec<_> = expected.iter().copied().collect();
            for x in 0..width {
                for y in 0..height {
                    let cell = Cell { x, y };
                    if x % 3 == 0 {
                        set.remove(cell);
                        expected.remove(&cell);
                    } else if y % 2 == 0 {
                        set.insert(cell);
                        expected.insert(cell);
                    }
                    assert_eq!(set.contains(cell), expected.contains(&cell));
                }
            }
            let actual: Vec<_> = set.iter().map(|cell| (cell.x, cell.y)).collect();
            let expected: Vec<_> = expected.iter().map(|cell| (cell.x, cell.y)).collect();
            assert_eq!(actual, expected);
            assert!(original.iter().eq(original_cells));
            for cell in [Cell { x: width, y: 0 }, Cell { x: 0, y: height }] {
                assert!(!set.contains(cell));
                set.remove(cell);
            }
        }
    }
}
