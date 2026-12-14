//! SH `FloatUpdate::update`: water height affects the object; rocking affects only its drawable.
use crate::skirmish::{Skirmish, physical_ocl::transform};
use num_traits::ToPrimitive;

impl Skirmish {
    pub(in crate::skirmish) fn construct_float(&mut self, id: usize, ordinal: usize) {
        let actor = &mut self.entities[id];
        let enabled = self.catalog[actor.type_index].behavior.float_updates[ordinal];
        actor.behaviors.float_updates.push(enabled);
    }

    pub(in crate::skirmish) fn update_float(&mut self, id: usize, ordinal: usize) -> i32 {
        if self.entities[id].behaviors.float_updates[ordinal] {
            let [x, y] = self.entities[id].position;
            // The source leaves waterZ uninitialized without a handle. Such enabled
            // placements must be rejected at admission, rather than inventing a floor.
            let water = self
                .movement_terrain
                .water_surface_height([x, y])
                .expect("enabled FloatUpdate requires a native water handle");
            self.set_object_position(id, [x, y, water]);
        }
        let angle = self.update_frame().to_f32().expect("native logic frame");
        let yaw = (angle * 0.0291).sin() * 0.05;
        let pitch = (angle * 0.0515).sin() * 0.05;
        let actor = &mut self.entities[id];
        let z = actor
            .drawable
            .instance_matrix
            .as_ref()
            .map_or(0.0, |matrix| matrix[1][0].atan2(matrix[0][0]));
        let mut basis = transform::yaw(z);
        transform::rotate(&mut basis, [0.0, yaw, 0.0]);
        transform::rotate(&mut basis, [pitch, 0.0, 0.0]);
        actor.set_client_instance_matrix(basis.map(|row| [row[0], row[1], row[2], 0.0]));
        1
    }
}

#[cfg(test)]
mod tests {
    use crate::skirmish::{
        Kind,
        tests::{game, register_update},
    };
    use crate::terrain::WaterPolygon;

    #[test]
    fn disabled_float_still_rocks_without_moving_or_rotating_the_object() {
        let mut game = game();
        let kind = game
            .catalog
            .iter()
            .position(|unit| unit.kind == Kind::Tank)
            .unwrap();
        game.catalog[kind].behavior.float_updates.push(false);
        register_update(&mut game.catalog[kind], "FloatUpdate");
        let id = game.spawn(kind, 0, [80.0, 80.0], true);
        game.set_object_orientation(id, 1.25);
        let old_position = game.object_position(id);
        game.tick = 30;
        game.update_float(id, 0);
        let matrix = game.entities[id].drawable_instance_matrix().unwrap();
        assert!(matrix[0][2].abs() > 0.02);
        assert!(matrix[1][2].abs() > 0.02);
        assert_eq!(game.entities[id].facing.to_bits(), 1.25_f32.to_bits());
        assert_eq!(
            game.object_position(id).map(f32::to_bits),
            old_position.map(f32::to_bits)
        );
    }

    #[test]
    fn enabled_float_uses_water_surface_even_when_terrain_is_higher() {
        let mut game = game();
        let kind = game
            .catalog
            .iter()
            .position(|unit| unit.kind == Kind::Tank)
            .unwrap();
        game.catalog[kind].behavior.float_updates.push(true);
        register_update(&mut game.catalog[kind], "FloatUpdate");
        game.movement_terrain.set_water_polygons(vec![
            WaterPolygon::new(vec![[0, 0, 10], [300, 0, 10], [300, 300, 10], [0, 300, 10]])
                .unwrap(),
        ]);
        let id = game.spawn(kind, 0, [80.0, 80.0], true);
        game.set_object_position(id, [80.0, 80.0, 50.0]);
        game.update_float(id, 0);
        assert_eq!(
            game.object_position(id).map(f32::to_bits),
            [80.0_f32, 80.0, 10.0].map(f32::to_bits)
        );
    }

    #[test]
    fn scheduled_float_rocks_each_frame_and_obeys_native_disabled_mask() {
        let mut game = game();
        let mut boat =
            crate::skirmish::tests::fixture_type(crate::skirmish::Faction::China, Kind::Vehicle);
        boat.behavior.float_updates.push(false);
        register_update(&mut boat, "FloatUpdate");
        let kind = game.catalog.len();
        game.catalog.push(boat);
        let id = game.spawn(kind, 0, [80.0, 80.0], true);
        game.tick = 30;
        game.run_object_updates();
        let first = game.entities[id].drawable_instance_matrix().unwrap();
        assert!(first[0][2].abs() > 0.02);
        game.set_disabled_held(id);
        game.tick += 1;
        game.run_object_updates();
        assert_eq!(
            game.entities[id]
                .drawable_instance_matrix()
                .unwrap()
                .map(|row| row.map(f32::to_bits)),
            first.map(|row| row.map(f32::to_bits)),
        );
        game.clear_disabled_held(id);
        game.tick += 1;
        game.run_object_updates();
        let next = game.entities[id].drawable_instance_matrix().unwrap();
        assert!((next[0][2] - first[0][2]).abs() > 0.0001);
    }
}
