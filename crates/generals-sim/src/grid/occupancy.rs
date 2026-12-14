//! Actor-relative `checkForMovement` classes for one requested cell.
use super::{Cell, QUERY_PAGE_SIZE, RouteUnits};
use std::cell::RefCell;

// These independent bits describe query policy, not terrain or retained INFO.
pub const FIXED_ALLY: u8 = 1;
pub const MOVING_ALLY: u8 = 2;
pub const FIXED_ENEMY: u8 = 4;
pub const TRANSIENT_ALLY: u8 = 8;
pub const TRANSIENT_ENEMY: u8 = 16;
pub const GOAL: u8 = 32;
pub const WIDTH_BLOCKER: u8 = 64;
pub const IDLE_POSITION: u8 = 128;

type FlagPage = Box<[Option<u8>; QUERY_PAGE_SIZE]>;

struct Flags {
    pages: RefCell<Vec<Option<FlagPage>>>,
}

impl Flags {
    fn get(&self, index: usize) -> Option<u8> {
        self.pages.borrow().get(index / QUERY_PAGE_SIZE)?.as_ref()?[index % QUERY_PAGE_SIZE]
    }

    fn insert(&self, index: usize, flags: u8) {
        let mut pages = self.pages.borrow_mut();
        let page_index = index / QUERY_PAGE_SIZE;
        if pages.len() <= page_index {
            pages.resize_with(page_index + 1, || None);
        }
        let page = pages[page_index].get_or_insert_with(|| Box::new([None; QUERY_PAGE_SIZE]));
        page[index % QUERY_PAGE_SIZE] = Some(flags);
    }
}

pub struct ActorOccupancy<'a> {
    pub(crate) game: &'a crate::skirmish::Skirmish,
    pub(crate) actor: usize,
    pub(crate) layer: u8,
    flags: Flags,
}

impl<'a> ActorOccupancy<'a> {
    pub(crate) const fn new(game: &'a crate::skirmish::Skirmish, actor: usize, layer: u8) -> Self {
        Self {
            game,
            actor,
            layer,
            flags: Flags {
                pages: RefCell::new(Vec::new()),
            },
        }
    }

    fn cell_flags(&self, cell: Cell) -> u8 {
        let Some(index) = self.cell_index(cell) else {
            return self.compute_cell_flags(cell);
        };
        if let Some(flags) = self.flags.get(index) {
            return flags;
        }
        // The query borrows the game immutably; claims and actor policy cannot
        // change until this context is dropped. Empty cells are cached too.
        let flags = self.compute_cell_flags(cell);
        self.flags.insert(index, flags);
        flags
    }
}

impl RouteUnits<'_> {
    pub(crate) fn cell_flags(&self, cell: Cell) -> u8 {
        if let Some(actor) = &self.actor {
            return actor.cell_flags(cell);
        }
        // Standalone queries retain their explicit owned collision inputs.
        [
            (&self.fixed_allies, FIXED_ALLY),
            (&self.moving_allies, MOVING_ALLY),
            (&self.fixed_enemies, FIXED_ENEMY),
            (&self.transient_allies, TRANSIENT_ALLY),
            (&self.transient_enemies, TRANSIENT_ENEMY),
            (&self.goal_flags, GOAL),
            (&self.width_blockers, WIDTH_BLOCKER),
            (&self.idle_positions, IDLE_POSITION),
        ]
        .into_iter()
        .fold(0, |flags, (cells, bit)| {
            flags | if cells.contains(&cell) { bit } else { 0 }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupancy_memo_retains_zero_without_allocating_unvisited_pages() {
        let flags = Flags {
            pages: RefCell::new(Vec::new()),
        };
        let cells = [(10_000, GOAL), (0, 0), (63, FIXED_ALLY), (64, u8::MAX)];
        for (index, expected) in cells {
            assert_eq!(flags.get(index), None);
            flags.insert(index, expected);
            assert_eq!(flags.get(index), Some(expected));
        }
        for (index, expected) in cells.into_iter().rev() {
            assert_eq!(flags.get(index), Some(expected));
        }
        for index in [1, 62, 65, 9999, 10_001] {
            assert_eq!(flags.get(index), None);
        }
        assert_eq!(flags.pages.borrow().iter().flatten().count(), 3);
        assert_eq!(
            flags
                .pages
                .borrow()
                .iter()
                .flatten()
                .flat_map(|page| page.iter())
                .flatten()
                .count(),
            4
        );
    }
}
