//! Indexed cell metadata for one native search. Storage changes neither
//! neighbor traversal nor any cost, admission or open-list ordering.

use super::{Grid, RouteUnits};

pub(super) const BLOCKED: u8 = 1;
pub(super) const OBSTACLE: u8 = 2;
pub(super) const FIXED: u8 = 4;
pub(super) const MOVING: u8 = 8;
pub(super) const ENEMY: u8 = 16;
pub(super) const GOAL: u8 = 32;
pub(super) const TRANSIENT: u8 = 64;
pub(super) const INFO: u8 = 128;

type Page = Box<[Option<u8>; crate::grid::QUERY_PAGE_SIZE]>;

// Search borrows one immutable grid/context, including its retained INFO Arc.
// Only inspected cells need metadata; this cache is dropped before publication.
pub(super) struct Flags<'a> {
    grid: &'a Grid,
    units: &'a RouteUnits<'a>,
    pages: std::cell::RefCell<Vec<Option<Page>>>,
}

impl<'a> Flags<'a> {
    pub(super) const fn new(grid: &'a Grid, units: &'a RouteUnits<'a>) -> Self {
        Self {
            grid,
            units,
            pages: std::cell::RefCell::new(Vec::new()),
        }
    }

    pub(super) fn at(&self, cell: super::Cell) -> u8 {
        let index = usize::from(cell.y) * usize::from(self.grid.width) + usize::from(cell.x);
        let page_index = index / crate::grid::QUERY_PAGE_SIZE;
        let offset = index % crate::grid::QUERY_PAGE_SIZE;
        if let Some(flags) = self
            .pages
            .borrow()
            .get(page_index)
            .and_then(Option::as_ref)
            .and_then(|page| page[offset])
        {
            return flags;
        }
        let flags = cell_flags(self.grid, self.units, cell);
        let mut pages = self.pages.borrow_mut();
        if pages.len() <= page_index {
            pages.resize_with(page_index + 1, || None);
        }
        let page =
            pages[page_index].get_or_insert_with(|| Box::new([None; crate::grid::QUERY_PAGE_SIZE]));
        page[offset] = Some(flags);
        flags
    }
}

fn cell_flags(grid: &Grid, units: &RouteUnits<'_>, cell: super::Cell) -> u8 {
    let obstacle = grid.obstacles.contains(cell);
    // The old producer adjusts ignored blocked bits only in obstacle cells.
    let blocked = if obstacle {
        grid.is_blocked(cell)
    } else {
        grid.blocked.contains(cell)
    };
    let mut flags = if blocked { BLOCKED } else { 0 };
    if obstacle {
        flags |= OBSTACLE;
    }
    for (cells, mask) in [
        (&units.fixed_allies, FIXED),
        (&units.moving_allies, MOVING),
        (&units.fixed_enemies, ENEMY),
        (&units.goal_flags, GOAL),
        (&units.transient_allies, TRANSIENT),
        (&units.transient_enemies, TRANSIENT),
    ] {
        if cells.contains(&cell) {
            flags |= mask;
        }
    }
    if units.has_info(cell) {
        flags |= INFO;
    }
    flags
}

pub(super) fn actor(units: &RouteUnits<'_>, cell: super::Cell) -> u8 {
    use crate::grid::occupancy as claims;
    let flags = units.cell_flags(cell);
    let mut result = 0;
    for (source, target) in [
        (claims::FIXED_ALLY, FIXED),
        (claims::MOVING_ALLY, MOVING),
        (claims::FIXED_ENEMY, ENEMY),
        (claims::GOAL, GOAL),
        (claims::TRANSIENT_ALLY | claims::TRANSIENT_ENEMY, TRANSIENT),
    ] {
        if flags & source != 0 {
            result |= target;
        }
    }
    result
}

#[cfg(test)]
mod tests;
