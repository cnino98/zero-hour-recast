//! `TerrainLogic` polygon-water handles and retained Real transition heights.
use crate::skirmish::CELL_SIZE;
use crate::skirmish::LOGIC_FRAMES_PER_SECOND;
// TerrainLogic dynamic water records use the original fixed capacity.
const MAX_DYNAMIC_WATER_RECORDS: usize = 64;
use super::{CellType, TerrainMap, WaterPolygon, source_integer_real, water_height};
use crate::Cell;
use crate::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
use num_traits::ToPrimitive;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Entry {
    index: usize,
    change: f32,
    target: f32,
    damage: f32,
    current: f32,
}

pub struct Change {
    pub bounds: [[f32; 2]; 2],
    pub damage: f32,
    pub reclassify: bool,
}

impl WaterPolygon {
    /// Retains the native case-sensitive trigger name used by script water handles.
    /// # Errors
    /// Rejects invalid original polygon arithmetic.
    pub fn named(name: String, points: Vec<[i32; 3]>) -> Result<Self, &'static str> {
        let mut polygon = Self::new(points)?;
        polygon.name = name;
        Ok(polygon)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    #[must_use]
    pub fn points(&self) -> &[[i32; 3]] {
        &self.points
    }
}

impl TerrainMap {
    /// Retains the original heightmap vertices used by classifyMapCell.
    /// # Errors
    /// Rejects a corner array that does not cover the admitted map.
    pub fn set_water_classification_heights(
        &mut self,
        heights: Vec<f32>,
        centers: Vec<f32>,
    ) -> Result<(), &'static str> {
        if heights.len() != (usize::from(self.width) + 1) * (usize::from(self.height) + 1)
            || centers.len() != usize::from(self.width) * usize::from(self.height)
            || heights
                .iter()
                .chain(&centers)
                .any(|height| !height.is_finite())
        {
            return Err("Invalid water classification heightmap corners");
        }
        self.water_corners = heights;
        self.water_centers = centers;
        Ok(())
    }

    pub(crate) const fn water_revision(&self) -> u64 {
        self.water_revision
    }
    pub(crate) fn water_polygons(&self) -> &[WaterPolygon] {
        &self.water_polygons
    }

    pub(crate) fn schedule_water_height(
        &mut self,
        name: &str,
        target: f32,
        seconds: f32,
        damage: f32,
    ) {
        // Source checks capacity before removing an earlier entry for this handle.
        if self.dynamic_water.len() >= MAX_DYNAMIC_WATER_RECORDS {
            return;
        }
        let Some(index) = self
            .water_polygons
            .iter()
            .position(|water| water.name == name)
        else {
            return;
        };
        if let Some(old) = self
            .dynamic_water
            .iter()
            .position(|entry| entry.index == index)
        {
            self.dynamic_water.swap_remove(old);
        }
        let current = source_integer_real(self.water_polygons[index].points[0][2]);
        self.dynamic_water.push(Entry {
            index,
            change: (target - current) / (LOGIC_FRAMES_PER_SECOND_REAL * seconds),
            target,
            damage,
            current,
        });
    }

    pub(crate) fn change_water_height(
        &mut self,
        name: &str,
        height: f32,
        damage: f32,
        force: bool,
    ) -> Option<Change> {
        let index = self
            .water_polygons
            .iter()
            .position(|water| water.name == name)?;
        Some(self.set_water_height(index, height, damage, force))
    }

    pub(crate) const fn dynamic_water_count(&self) -> usize {
        self.dynamic_water.len()
    }

    pub(crate) fn advance_water_entry(&mut self, index: usize, frame: u64) -> (Change, bool) {
        let entry = &self.dynamic_water[index];
        let next = entry.current + entry.change;
        let final_step = if entry.change > 0.0 {
            next >= entry.target
        } else {
            next <= entry.target
        };
        let height = if final_step { entry.target } else { next };
        let damage = if final_step || frame.is_multiple_of(u64::from(LOGIC_FRAMES_PER_SECOND)) {
            entry.damage
        } else {
            0.0
        };
        let polygon = entry.index;
        if !final_step {
            self.dynamic_water[index].current = next;
        }
        (
            self.set_water_height(polygon, height, damage, final_step),
            final_step,
        )
    }

    pub(crate) fn complete_water_entry(&mut self, index: usize) {
        // The source copy loop assigns the final slot into index before shrinking.
        self.dynamic_water.swap_remove(index);
    }

    fn set_water_height(&mut self, index: usize, height: f32, damage: f32, force: bool) -> Change {
        let polygon = &mut self.water_polygons[index];
        let previous = polygon.points[0][2];
        let integer = height
            .trunc()
            .to_i32()
            .expect("admitted native water height");
        let changed = polygon.points.iter().any(|point| point[2] != integer);
        let mut bounds = [[f32::INFINITY; 2], [f32::NEG_INFINITY; 2]];
        for point in &mut polygon.points {
            point[2] = integer;
            for axis in 0..2 {
                let coordinate = source_integer_real(point[axis]);
                bounds[0][axis] = bounds[0][axis].min(coordinate);
                bounds[1][axis] = bounds[1][axis].max(coordinate);
            }
        }
        if changed {
            self.water_revision = self.water_revision.wrapping_add(1);
        }
        Change {
            bounds,
            damage: if integer > previous { damage } else { 0.0 },
            reclassify: force || previous != integer,
        }
    }

    pub(crate) fn reset_water(&mut self) {
        self.dynamic_water.clear();
        for water in &mut self.water_polygons {
            water.points.clone_from(&water.initial_points);
        }
        self.water_revision = self.water_revision.wrapping_add(1);
        if !self.water_corners.is_empty() {
            self.reclassify_water(&[]);
        }
    }

    pub(crate) fn reclassify_water(&mut self, obstacles: &[Cell]) {
        self.navigation_revision += 1;
        let stride = usize::from(self.width) + 1;
        let underwater: Vec<_> = self
            .water_corners
            .iter()
            .enumerate()
            .map(|(index, &ground)| {
                let x = u16::try_from(index % stride).expect("map corner");
                let y = u16::try_from(index / stride).expect("map corner");
                water_height(
                    &self.water_polygons,
                    [f32::from(x) * CELL_SIZE, f32::from(y) * CELL_SIZE],
                )
                .expect("admitted water geometry")
                .is_some_and(|water| ground < water)
            })
            .collect();
        let mut cliffs = Vec::new();
        let mut water = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                let cell = Cell { x, y };
                let index = usize::from(y) * usize::from(self.width) + usize::from(x);
                if self.source_cliffs[index] & 4 != 0 {
                    cliffs.push(cell);
                }
                let corner = usize::from(y) * stride + usize::from(x);
                if [corner, corner + 1, corner + stride, corner + stride + 1]
                    .iter()
                    .any(|&index| underwater[index])
                {
                    water.push(cell);
                }
            }
        }
        for cell in &mut self.cells {
            cell.kind = CellType::Clear;
            cell.pinched = false;
        }
        for cell in cliffs {
            let index = usize::from(cell.y) * usize::from(self.width) + usize::from(cell.x);
            self.cells[index].kind = CellType::Cliff;
        }
        for cell in water {
            let index = usize::from(cell.y) * usize::from(self.width) + usize::from(cell.x);
            self.cells[index].kind = CellType::Water;
        }
        for cell in obstacles {
            let index = usize::from(cell.y) * usize::from(self.width) + usize::from(cell.x);
            self.cells[index].kind = CellType::Obstacle;
        }
        self.mark_cliff_border();
        for cell in &mut self.cells {
            if cell.pinched && matches!(cell.kind, CellType::Clear) {
                cell.kind = CellType::Cliff;
            }
        }
        self.mark_cliff_border();
        self.path_changes.clear();
        self.rubble.clear();
        for bridge in &self.bridges {
            for (cell, data) in &bridge.cells {
                if data.connect_ground || matches!(data.kind, CellType::Impassable) {
                    continue;
                }
                let index = usize::from(cell.y) * usize::from(self.width) + usize::from(cell.x);
                let corner = [f32::from(cell.x) * CELL_SIZE, f32::from(cell.y) * CELL_SIZE];
                let center = [corner[0] + 5.0, corner[1] + 5.0];
                if self.water_centers[index] + 10.0 > bridge.geometry.height(center)
                    && !matches!(self.cells[index].kind, CellType::Obstacle)
                {
                    self.cells[index].kind = CellType::BridgeImpassable;
                }
            }
        }
    }
}

impl TerrainMap {
    pub(super) fn validate_saved_water(&self) -> Result<(), &'static str> {
        if self.dynamic_water.len() > MAX_DYNAMIC_WATER_RECORDS
            || self.dynamic_water.iter().any(|entry| {
                entry.index >= self.water_polygons.len()
                    || [entry.change, entry.target, entry.damage, entry.current]
                        .into_iter()
                        .any(|value| !value.is_finite())
            })
        {
            return Err("Invalid saved dynamic-water transition");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terrain() -> TerrainMap {
        let mut terrain = TerrainMap::classify(6, 6, [Cell { x: 2, y: 2 }], []).unwrap();
        terrain
            .set_water_classification_heights(vec![5.0; 49], vec![5.0; 36])
            .unwrap();
        terrain.set_water_polygons(vec![
            WaterPolygon::named(
                "Reservoir".into(),
                vec![[0, 0, 0], [60, 0, 0], [60, 60, 0], [0, 60, 0]],
            )
            .unwrap(),
        ]);
        terrain
    }

    #[test]
    fn fractional_water_clock_retains_real_height_until_integer_crossings_and_final_damage() {
        let mut terrain = terrain();
        terrain.schedule_water_height("Reservoir", 15.0, 1.0, 7.0);
        let (change, complete) = terrain.advance_water_entry(0, 1);
        assert!(!complete);
        assert!(!change.reclassify);
        assert_eq!(terrain.water_polygons[0].points[0][2], 0);
        assert_eq!(change.damage.to_bits(), 0.0_f32.to_bits());
        for frame in 2..30 {
            terrain.advance_water_entry(0, frame);
        }
        let (change, complete) = terrain.advance_water_entry(0, 30);
        assert!(complete);
        // setWaterHeight and its callbacks run while the entry remains queued.
        assert_eq!(terrain.dynamic_water_count(), 1);
        terrain.complete_water_entry(0);
        assert!(change.reclassify);
        assert_eq!(terrain.water_polygons[0].points[0][2], 15);
        assert_eq!(change.damage.to_bits(), 7.0_f32.to_bits());
        assert_eq!(terrain.dynamic_water_count(), 0);
    }

    #[test]
    fn dynamic_reclassification_preserves_obstacles_and_rebuilds_raw_cliffs_on_lowering() {
        let mut terrain = terrain();
        terrain
            .change_water_height("Reservoir", 10.9, 1.0, true)
            .unwrap();
        terrain.reclassify_water(&[Cell { x: 3, y: 3 }]);
        assert!(matches!(
            terrain.cell(Cell { x: 2, y: 2 }).unwrap().kind,
            CellType::Water
        ));
        assert!(matches!(
            terrain.cell(Cell { x: 3, y: 3 }).unwrap().kind,
            CellType::Obstacle
        ));
        let change = terrain
            .change_water_height("Reservoir", 0.0, 999.0, true)
            .unwrap();
        assert_eq!(change.damage.to_bits(), 0.0_f32.to_bits());
        terrain.reclassify_water(&[Cell { x: 3, y: 3 }]);
        assert!(matches!(
            terrain.cell(Cell { x: 2, y: 2 }).unwrap().kind,
            CellType::Cliff
        ));
        assert!(matches!(
            terrain.cell(Cell { x: 3, y: 3 }).unwrap().kind,
            CellType::Obstacle
        ));
        terrain.reset_water();
        assert_eq!(terrain.water_polygons[0].points[0][2], 0);
    }

    #[test]
    fn flattening_sloped_water_updates_render_revision_without_changing_first_vertex_height() {
        let mut terrain = terrain();
        terrain.water_polygons[0].points[1][2] = 20;
        let revision = terrain.water_revision();
        let change = terrain
            .change_water_height("Reservoir", 0.0, 1.0, false)
            .unwrap();
        assert!(!change.reclassify);
        assert_ne!(terrain.water_revision(), revision);
        assert!(
            terrain.water_polygons[0]
                .points
                .iter()
                .all(|point| point[2] == 0)
        );
    }

    #[test]
    fn negative_transition_time_finishes_at_the_target_in_the_first_native_update() {
        let mut terrain = terrain();
        terrain.schedule_water_height("Reservoir", 15.0, -5.0, 7.0);
        let (change, complete) = terrain.advance_water_entry(0, 1);
        assert!(complete);
        assert_eq!(terrain.water_polygons[0].points[0][2], 15);
        assert_eq!(change.damage.to_bits(), 7.0_f32.to_bits());
        terrain.complete_water_entry(0);
        assert_eq!(terrain.dynamic_water_count(), 0);
    }

    #[test]
    fn replacing_a_transition_restarts_from_integer_polygon_height_and_capacity_precedes_replace() {
        let mut terrain = terrain();
        terrain.schedule_water_height("Reservoir", 10.0, 1.0, 1.0);
        terrain.advance_water_entry(0, 1);
        terrain.schedule_water_height("Reservoir", 30.0, 1.0, 2.0);
        assert_eq!(terrain.dynamic_water.len(), 1);
        assert_eq!(
            terrain.dynamic_water[0].current.to_bits(),
            0.0_f32.to_bits()
        );
        assert_eq!(terrain.dynamic_water[0].change.to_bits(), 1.0_f32.to_bits());
        for index in 1..64 {
            terrain.dynamic_water.push(Entry {
                index: 0,
                change: 1.0,
                target: source_integer_real(index),
                damage: 0.0,
                current: 0.0,
            });
        }
        terrain.schedule_water_height("Reservoir", 1000.0, 1.0, 3.0);
        assert_eq!(terrain.dynamic_water.len(), 64);
        assert_eq!(
            terrain.dynamic_water[0].target.to_bits(),
            30.0_f32.to_bits()
        );
    }
}
