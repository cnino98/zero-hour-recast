use super::{Terrain, VERTEX_BUFFER_TILE_LENGTH};
use bevy::prelude::*;
use generals_assets::HeightMap;
use num_traits::ToPrimitive;

impl Terrain {
    /// `BaseHeightMapRenderObjClass::Cast_Ray`, including the native bordered
    /// overhang, three bounding-box refinements and bottom/top triangle order.
    pub fn cast_ray(&self, segment: [Vec3; 2]) -> Option<Vec3> {
        let [start, end] = segment.map(|p| Vec3::new(p.x, -p.z, p.y) * 10.0);
        if !start.is_finite() || !end.is_finite() || !(end - start).is_finite() {
            return None;
        }
        let bounds = self.pick_cells(start, end)?;
        let border = i32::from(self.border);
        for offset in [1, 3] {
            for y in bounds[1] + border - offset..=bounds[3] + border + offset {
                for x in bounds[0] + border - offset..=bounds[2] + border + offset {
                    let point = |x: i32, y: i32| {
                        Vec3::new(
                            (x - border).to_f32().expect("native bordered cell")
                                * HeightMap::CELL_SIZE,
                            (y - border).to_f32().expect("native bordered cell")
                                * HeightMap::CELL_SIZE,
                            self.clip_height(x, y) * HeightMap::HEIGHT_SCALE,
                        )
                    };
                    let corners = [
                        point(x, y),
                        point(x + 1, y),
                        point(x + 1, y + 1),
                        point(x, y + 1),
                    ];
                    for triangle in [
                        [corners[0], corners[1], corners[2]],
                        [corners[2], corners[3], corners[0]],
                    ] {
                        if let Some(t) =
                            crate::input::picking::intersect_triangle(start, end - start, triangle)
                            && t < 1.0
                        {
                            // Source uses `hit = hit || Collide(...)`: after
                            // its first hit, later triangle calls short circuit.
                            let contact = start + (end - start) * t;
                            return Some(Vec3::new(contact.x, contact.z, -contact.y) * 0.1);
                        }
                    }
                }
            }
        }
        None
    }

    fn clip_height(&self, x: i32, y: i32) -> f32 {
        let x =
            usize::try_from(x.clamp(0, i32::from(self.raw_width) - 1)).expect("clamped terrain x");
        let y =
            usize::try_from(y.clamp(0, i32::from(self.raw_height) - 1)).expect("clamped terrain y");
        f32::from(self.heights[y * usize::from(self.raw_width) + x])
    }

    fn pick_cells(&self, start: Vec3, end: Vec3) -> Option<[i32; 4]> {
        let overhang = f32::from(2 * VERTEX_BUFFER_TILE_LENGTH + self.border);
        let mut minimum = Vec3::new(
            -overhang * 10.0,
            -overhang * 10.0,
            f32::from(self.minimum_raw_height) * HeightMap::HEIGHT_SCALE,
        );
        let mut maximum = Vec3::new(
            (f32::from(self.raw_width) + overhang) * 10.0,
            (f32::from(self.raw_height) + overhang) * 10.0,
            f32::from(self.maximum_raw_height) * HeightMap::HEIGHT_SCALE,
        );
        let mut previous = [Vec3::splat(f32::MAX); 2];
        let mut hit = [false; 2];
        let mut bounds = [0; 4];
        for iteration in 0..3 {
            // AABoxClass::Init stores center/extent; CollisionMath rebuilds
            // min/max from them before its aligned-box test.
            let center = (minimum + maximum) * 0.5;
            let extent = (maximum - minimum) * 0.5;
            let mut changed = false;
            if let Some(p0) = box_contact(start, end, center - extent, center + extent) {
                changed |= previous[0] != p0;
                previous[0] = p0;
                hit[0] = true;
                if let Some(p1) = box_contact(end, start, center - extent, center + extent) {
                    changed |= previous[1] != p1;
                    previous[1] = p1;
                    hit[1] = true;
                }
            }
            if !hit.into_iter().all(|value| value) {
                return None;
            }
            if !changed {
                break;
            }
            bounds = cell_bounds(previous);
            if iteration == 2 {
                break;
            }
            [minimum, maximum] = self.cell_box(bounds);
        }
        Some(bounds)
    }
    fn cell_box(&self, bounds: [i32; 4]) -> [Vec3; 2] {
        let mut low = f32::from(self.maximum_raw_height);
        let mut high: f32 = 0.0;
        for y in bounds[1]..=bounds[3] {
            for x in bounds[0]..=bounds[2] {
                let height =
                    self.clip_height(x + i32::from(self.border), y + i32::from(self.border));
                low = low.min(height);
                high = high.max(height);
            }
        }
        let minimum = Vec3::new(
            (bounds[0] - 1)
                .to_f32()
                .expect("native terrain search cell")
                * 10.0,
            (bounds[1] - 1)
                .to_f32()
                .expect("native terrain search cell")
                * 10.0,
            (low - 1.0) * HeightMap::HEIGHT_SCALE,
        );
        let maximum = Vec3::new(
            (bounds[2] + 1)
                .to_f32()
                .expect("native terrain search cell")
                * 10.0,
            (bounds[3] + 1)
                .to_f32()
                .expect("native terrain search cell")
                * 10.0,
            (high + 1.0) * HeightMap::HEIGHT_SCALE,
        );
        [minimum, maximum]
    }
}

fn cell_bounds(previous: [Vec3; 2]) -> [i32; 4] {
    [
        (previous[0].x.min(previous[1].x) / 10.0)
            .floor()
            .to_i32()
            .expect("clipped native ray bounds"),
        (previous[0].y.min(previous[1].y) / 10.0)
            .floor()
            .to_i32()
            .expect("clipped native ray bounds"),
        (previous[0].x.max(previous[1].x) / 10.0)
            .ceil()
            .to_i32()
            .expect("clipped native ray bounds"),
        (previous[0].y.max(previous[1].y) / 10.0)
            .ceil()
            .to_i32()
            .expect("clipped native ray bounds"),
    ]
}

// CollisionMath::Test_Aligned_Box / Collide(LineSeg,AABox), including the
// pinned inside-box fix and strict result.Fraction < 1 endpoint admission.
fn box_contact(start: Vec3, end: Vec3, minimum: Vec3, maximum: Vec3) -> Option<Vec3> {
    let delta = end - start;
    let mut times = Vec3::splat(-1.0);
    let mut inside = true;
    for axis in 0..3 {
        let plane = if start[axis] < minimum[axis] {
            Some(minimum[axis])
        } else if start[axis] > maximum[axis] {
            Some(maximum[axis])
        } else {
            None
        };
        if let Some(plane) = plane {
            inside = false;
            if delta[axis] != 0.0 {
                times[axis] = (plane - start[axis]) / delta[axis];
            }
        }
    }
    if inside {
        return Some(start);
    }
    let mut axis = 0;
    for next in 1..3 {
        if times[next] > times[axis] {
            axis = next;
        }
    }
    let fraction = times[axis];
    if !(0.0..1.0).contains(&fraction) {
        return None;
    }
    let contact = start + delta * fraction;
    (0..3)
        .filter(|other| *other != axis)
        .all(|other| contact[other] >= minimum[other] && contact[other] <= maximum[other])
        .then_some(contact)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_pick_starts_at_camera_eye_and_uses_twice_far_depth_at_scaled_viewport() {
        use bevy::{
            asset::AssetEvent,
            ecs::schedule::SingleThreadedExecutor,
            render::{camera::camera_system, texture::ManualTextureViews},
            window::{
                PrimaryWindow, WindowCreated, WindowResized, WindowResolution,
                WindowScaleFactorChanged,
            },
        };
        let mut world = World::new();
        world.init_resource::<Messages<WindowResized>>();
        world.init_resource::<Messages<WindowCreated>>();
        world.init_resource::<Messages<WindowScaleFactorChanged>>();
        world.init_resource::<Messages<AssetEvent<Image>>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<ManualTextureViews>();
        world.spawn((
            Window {
                resolution: WindowResolution::new(640, 400).with_scale_factor_override(2.0),
                ..default()
            },
            PrimaryWindow,
        ));
        let transform =
            Transform::from_xyz(1.5, 0.25, -1.5).looking_at(Vec3::new(1.5, 0.0, -1.5), Vec3::Z);
        let camera = world
            .spawn((
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    near: 1.0,
                    far: 5.0,
                    ..default()
                }),
                transform,
                GlobalTransform::from(transform),
            ))
            .id();
        let mut prepare = Schedule::default();
        prepare.set_executor(SingleThreadedExecutor::new());
        prepare.add_systems(camera_system);
        prepare.run(&mut world);
        let camera_data = world.get::<Camera>(camera).unwrap();
        let global = world.get::<GlobalTransform>(camera).unwrap();
        let projection = world.get::<Projection>(camera).unwrap();
        let cursor = Vec2::new(160.0, 100.0);
        let [start, end] =
            crate::input::picking::pick_segment((camera_data, global, projection), cursor).unwrap();
        assert_eq!(start, transform.translation);
        assert!(((end - start).length() - 10.0).abs() < 0.00001);
        assert!(
            camera_data
                .viewport_to_world(global, cursor)
                .unwrap()
                .origin
                .y
                < 0.0
        );
        let terrain = crate::world::terrain::tests::terrain().unwrap();
        let hit = terrain.cast_ray([start, end]).unwrap();
        assert!((hit - Vec3::new(1.5, 0.0, -1.5)).length() < 0.00001);
    }

    #[test]
    fn finite_terrain_segment_preserves_inside_endpoints_and_two_sided_contact() {
        let terrain = crate::world::terrain::tests::terrain().unwrap();
        let ground = Vec3::new(1.25, 0.0, -1.75);
        assert_eq!(terrain.cast_ray([ground + Vec3::Y, ground]), None);
        // Both coarse-box directions must hit: the reverse ray reaches
        // this flat box only at its excluded endpoint.
        assert_eq!(terrain.cast_ray([ground, ground - Vec3::Y]), None);
        assert_eq!(
            terrain.cast_ray([ground - Vec3::Y, ground + Vec3::Y]),
            Some(ground)
        );
        assert_eq!(
            terrain.cast_ray([ground + Vec3::Y, ground + Vec3::Y * 0.1]),
            None
        );
        assert_eq!(terrain.cast_ray([ground, ground + Vec3::X]), None);
        let mut raised = terrain;
        raised.heights.fill(16);
        raised.heights[0] = 0;
        raised.maximum_raw_height = 16;
        let surface = ground + Vec3::Y;
        assert_eq!(
            raised.cast_ray([surface, surface - Vec3::Y * 0.25]),
            Some(surface)
        );
    }

    #[test]
    fn folded_terrain_retains_native_cell_encounter_order_instead_of_nearest_hit() {
        let mut terrain = crate::world::terrain::tests::terrain().unwrap();
        for row in terrain.heights.chunks_exact_mut(8) {
            row.copy_from_slice(&[0, 0, 0, 16, 0, 32, 0, 0]);
        }
        terrain.maximum_raw_height = 32;
        let contact = terrain
            .cast_ray([Vec3::new(4.5, 0.5, -1.5), Vec3::new(-0.5, 0.5, -1.5)])
            .unwrap();
        // At y=1.5 the first rising face is hit exactly on its diagonal.
        // Native Contains_Point projects its X-dominant clockwise face and
        // compares every edge >= 0; the zero edge disagrees with both negative
        // edges, rejecting both triangles there. The next falling face wins.
        assert!(
            (contact - Vec3::new(1.5, 0.5, -1.5)).length() < 0.00001,
            "native diagonal contact: {contact:?}"
        );
        // Move off that exact diagonal: the first rising cell now wins even
        // though the reverse ray meets the final falling face much sooner.
        let interior = terrain
            .cast_ray([Vec3::new(4.5, 0.5, -1.25), Vec3::new(-0.5, 0.5, -1.25)])
            .unwrap();
        assert!(
            (interior - Vec3::new(0.5, 0.5, -1.25)).length() < 0.00001,
            "native interior contact: {interior:?}"
        );
    }

    #[test]
    fn sloped_cell_uses_fixed_bottom_triangle_and_returns_unresampled_edge_height() {
        let mut terrain = crate::world::terrain::tests::terrain().unwrap();
        terrain.heights[2 * 8 + 3] = 16;
        terrain.maximum_raw_height = 16;
        let point = Vec3::new(0.75, 0.0, -0.25);
        let contact = terrain
            .cast_ray([point + Vec3::Y * 2.0, point - Vec3::Y])
            .unwrap();
        assert!((contact.y - 0.5).abs() < 0.00001);
        // sample() deliberately clamps its outer two raw rows; picking uses
        // the actual cell triangles even in that edge band.
        terrain.heights[1] = 16;
        let edge = Vec3::new(-1.25, 0.0, 1.75);
        let contact = terrain
            .cast_ray([edge + Vec3::Y * 2.0, edge - Vec3::Y])
            .unwrap();
        assert!((contact.y - 0.5).abs() < 0.00001);
        assert_ne!(
            contact.y.to_bits(),
            terrain.sample(Vec2::new(edge.x, -edge.z)).to_bits()
        );
    }

    #[test]
    fn aligned_box_keeps_inside_fix_parallel_miss_and_strict_endpoint() {
        let min = Vec3::ZERO;
        let max = Vec3::ONE;
        assert_eq!(
            box_contact(Vec3::splat(0.5), Vec3::splat(2.0), min, max),
            Some(Vec3::splat(0.5))
        );
        assert_eq!(
            box_contact(
                Vec3::new(-1.0, 0.5, 0.5),
                Vec3::new(0.0, 0.5, 0.5),
                min,
                max
            ),
            None
        );
        assert_eq!(
            box_contact(
                Vec3::new(-1.0, 0.5, 0.5),
                Vec3::new(-1.0, 2.0, 0.5),
                min,
                max
            ),
            None
        );
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/terrain/picking/installed.rs"
    ));
}
