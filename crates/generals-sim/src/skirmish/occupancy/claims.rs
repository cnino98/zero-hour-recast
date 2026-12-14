//! `PathfindCell`'s position and goal owners, addressed directly by layer/Y/X.
//! Rows and pages are allocated on writes; empty-cell reads allocate nothing.
use crate::grid::{LayerCell, QUERY_PAGE_SIZE};

mod snapshot;

type Owners = [Option<usize>; 2];
type Row = Vec<Option<Box<[Owners; QUERY_PAGE_SIZE]>>>;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Claims {
    #[serde(with = "snapshot")]
    layers: Vec<Vec<Row>>,
}

impl Claims {
    pub(super) const fn new() -> Self {
        Self { layers: Vec::new() }
    }

    pub(super) fn at(&self, node: LayerCell) -> Owners {
        let Some(row) = self
            .layers
            .get(usize::from(node.layer))
            .and_then(|rows| rows.get(usize::from(node.cell.y)))
        else {
            return [None; 2];
        };
        let x = usize::from(node.cell.x);
        row.get(x / QUERY_PAGE_SIZE)
            .and_then(Option::as_ref)
            .map_or([None; 2], |page| page[x % QUERY_PAGE_SIZE])
    }

    pub(super) fn set(&mut self, node: LayerCell, owners: Owners) {
        if owners == [None; 2] && self.at(node) == [None; 2] {
            return;
        }
        let layer = usize::from(node.layer);
        if self.layers.len() <= layer {
            self.layers.resize_with(layer + 1, Vec::new);
        }
        let rows = &mut self.layers[layer];
        let y = usize::from(node.cell.y);
        if rows.len() <= y {
            rows.resize_with(y + 1, Vec::new);
        }
        let row = &mut rows[y];
        let x = usize::from(node.cell.x);
        let index = x / QUERY_PAGE_SIZE;
        if row.len() <= index {
            row.resize_with(index + 1, || None);
        }
        let page = row[index].get_or_insert_with(|| Box::new([[None; 2]; QUERY_PAGE_SIZE]));
        page[x % QUERY_PAGE_SIZE] = owners;
    }

    pub(super) fn clear(&mut self) {
        self.layers.clear();
    }
}

#[cfg(test)]
mod tests;

impl Claims {
    pub(super) fn validate_persistence(&self, actors: usize, width: u16, height: u16) -> bool {
        self.layers.len() <= crate::terrain::PATH_LAYER_COUNT
            && self.layers.iter().all(|rows| {
                rows.len() <= usize::from(height)
                    && rows.iter().all(|row| {
                        row.len() <= usize::from(width).div_ceil(QUERY_PAGE_SIZE)
                            && row
                                .iter()
                                .flatten()
                                .all(|page| page.iter().flatten().flatten().all(|&id| id < actors))
                    })
            })
    }
}
