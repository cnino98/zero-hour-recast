//! `TerrainLogic::update` runs after scripts and before per-object updates.
use crate::skirmish::{DamageType, DeathType, Skirmish};
use crate::terrain::{WaterPolygon, dynamic_water::Change};

impl Skirmish {
    #[must_use]
    pub const fn water_revision(&self) -> u64 {
        self.movement_terrain.water_revision()
    }
    #[must_use]
    pub fn water_polygons(&self) -> &[WaterPolygon] {
        self.movement_terrain.water_polygons()
    }

    pub(in crate::skirmish) fn change_map_water(&mut self, name: &str, height: f32) {
        if let Some(change) = self
            .movement_terrain
            .change_water_height(name, height, 999_999.9, true)
        {
            self.apply_water_change(&change);
        }
    }

    pub(in crate::skirmish) fn update_dynamic_water(&mut self) {
        for index in (0..self.movement_terrain.dynamic_water_count()).rev() {
            let (change, complete) = self.movement_terrain.advance_water_entry(index, self.tick);
            self.apply_water_change(&change);
            if complete {
                self.movement_terrain.complete_water_entry(index);
            }
        }
    }

    fn apply_water_change(&mut self, change: &Change) {
        if change.reclassify {
            let obstacles: Vec<_> = self.registered_obstacle_cells().into_iter().collect();
            self.movement_terrain.reclassify_water(&obstacles);
            self.grid.restore_ground_terrain(&self.movement_terrain);
            self.rebuild_navigation_after_water();
        }
        if change.damage <= 0.0 {
            return;
        }
        let width = change.bounds[1][0] - change.bounds[0][0];
        let height = change.bounds[1][1] - change.bounds[0][1];
        let half = [width / 2.0, height / 2.0];
        let center = [change.bounds[0][0] + half[0], change.bounds[0][1] + half[1]];
        let squares = [width * width, height * height];
        let range = (squares[0] + squares[1]).sqrt();
        for id in self.partition.fastest_range_objects(center, range) {
            let position = self.entities[id].position;
            if self.entities[id].exists()
                && crate::skirmish::movement::distance_squared(center, position) < range * range
                && self
                    .movement_terrain
                    .water_surface_height(position)
                    .is_some_and(|water| self.ground_height(position) < water)
            {
                self.attempt_health_damage(
                    id,
                    None,
                    change.damage,
                    DamageType::Water,
                    DeathType::Normal,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Cell,
        skirmish::tests::game,
        terrain::{CellType, TerrainMap},
    };

    #[test]
    fn raised_water_changes_navigation_and_damages_even_an_airborne_object_over_flooded_ground() {
        let mut game = game();
        let mut terrain = TerrainMap::classify(100, 100, [], []).unwrap();
        terrain
            .set_water_classification_heights(vec![0.0; 10_201], vec![0.0; 10_000])
            .unwrap();
        terrain.set_water_polygons(vec![
            WaterPolygon::named(
                "Flood".into(),
                vec![[100, 100, 0], [500, 100, 0], [500, 500, 0], [100, 500, 0]],
            )
            .unwrap(),
        ]);
        game.movement_terrain = terrain;
        let id = game.spawn(6, 0, [300.0, 300.0], true);
        game.set_object_position(id, [300.0, 300.0, 1000.0]);
        game.update_ground_contacts();
        let before = game.entities[id].health;
        game.movement_terrain
            .schedule_water_height("Flood", 10.0, 1.0 / 30.0, 7.0);
        game.update_dynamic_water();
        assert_eq!(game.entities[id].health.to_bits(), (before - 7.0).to_bits());
        assert!(matches!(
            game.movement_terrain
                .cell(Cell { x: 30, y: 30 })
                .unwrap()
                .kind,
            CellType::Water
        ));
        assert_eq!(game.water_polygons()[0].points()[0][2], 10);
        game.change_map_water("Unknown", 50.0);
        assert_eq!(game.water_polygons()[0].points()[0][2], 10);
    }
}
