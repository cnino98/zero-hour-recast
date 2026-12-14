//! SH `W3DRadar::setShroudLevel`: inclusive rectangles in cell-change order.
use crate::hud::radar::{LAST_RASTER_PIXEL, RASTER_SIZE};
use bevy::prelude::Vec2;
use generals_sim::skirmish::{Skirmish, visibility::Status};
use num_traits::ToPrimitive;

pub(super) struct Paint {
    factors: Vec<u8>,
    identity: Option<(u32, usize)>,
    revision: u64,
}

impl Paint {
    pub(super) fn new() -> Self {
        Self {
            factors: vec![255; usize::from(RASTER_SIZE).pow(2)],
            identity: None,
            revision: 0,
        }
    }

    pub(super) fn factor(&self, x: u16, y: u16) -> u8 {
        self.factors[usize::from(y) * usize::from(RASTER_SIZE) + usize::from(x)]
    }

    pub(super) fn refresh(&mut self, game: &Skirmish, viewer: usize, generation: u32, world: Vec2) {
        let reset = self.identity != Some((generation, viewer))
            || game.visibility_revision() < self.revision;
        if reset {
            self.factors.fill(255);
        }
        let mut changes: Vec<_> = game
            .visibility_cells(viewer)
            .filter(|(_, _, revision)| reset || *revision > self.revision)
            .collect();
        // A refresh writes all cells in partition order. Normal updates preserve
        // edge-trigger ordering; one final opaque write per cell is sufficient.
        if !reset {
            changes.sort_by_key(|(_, _, revision)| *revision);
        }
        for (cell, status, _) in changes {
            self.paint(cell, game.visibility_cell_size(), world, &status);
        }
        self.identity = Some((generation, viewer));
        self.revision = game.visibility_revision();
    }

    fn paint(&mut self, cell: [u16; 2], size: f32, world: Vec2, status: &Status) {
        let sample = world / f32::from(RASTER_SIZE);
        let project = |axis: usize, value: u32| {
            (value.to_f32().expect("partition coordinate") * size / sample[axis])
                .trunc()
                .clamp(0.0, f32::from(LAST_RASTER_PIXEL))
                .to_usize()
                .expect("clipped radar pixel")
        };
        let low = [
            project(0, u32::from(cell[0])),
            project(1, u32::from(cell[1])),
        ];
        let high = [
            project(0, u32::from(cell[0]) + 1),
            project(1, u32::from(cell[1]) + 1),
        ];
        let factor = match status {
            Status::Clear | Status::Partial => 255,
            Status::Fogged => 128,
            Status::Shrouded => 0,
        };
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                self.factors[y * usize::from(RASTER_SIZE) + x] = factor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_cells_overwrite_shared_edges_in_actual_transition_order() {
        let mut paint = Paint::new();
        let world = Vec2::splat(1280.0);
        paint.paint([1, 0], 40.0, world, &Status::Clear);
        paint.paint([0, 0], 40.0, world, &Status::Shrouded);
        // Cell zero's inclusive right/top edges overwrite its clear neighbor.
        assert_eq!(paint.factor(4, 2), 0);
        assert_eq!(paint.factor(5, 2), 255);
        paint.paint([1, 0], 40.0, world, &Status::Fogged);
        assert_eq!(paint.factor(4, 2), 128);
        assert_eq!(paint.factor(3, 2), 0);
        assert_eq!(paint.factor(8, 4), 128);
        assert_eq!(paint.factor(8, 5), 255);
    }
}
