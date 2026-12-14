use super::Terrain;
use crate::content::world_data::RENDER_TO_SOURCE;
use bevy::{camera::CameraProjection, prelude::*};

/// `W3DParticleSys` uses a terrain-clipped box in native XYZ world coordinates.
pub struct ParticleViewBounds {
    center: Vec3,
    extent: Vec3,
}

impl Terrain {
    pub(crate) fn particle_view_bounds(
        &self,
        camera: &Transform,
        projection: &PerspectiveProjection,
    ) -> ParticleViewBounds {
        let corners = projection.get_frustum_corners(-projection.near, -projection.far);
        let corners = corners.map(|point| {
            let world = camera.transform_point(point.into()) * RENDER_TO_SOURCE;
            Vec3::new(world.x, -world.z, world.y)
        });
        let ground = self.minimum_height();
        ParticleViewBounds::clip_to_ground(corners, ground)
    }
}

impl ParticleViewBounds {
    /// `BaseHeightMap::getMaximumVisibleBox` keeps the near corners and clips
    /// each near-to-far edge only where it crosses the minimum terrain height.
    fn clip_to_ground(mut corners: [Vec3; 8], ground: f32) -> Self {
        let (near, far) = corners.split_at_mut(4);
        for (&start, end) in near.iter().zip(far) {
            let edge = *end - start;
            if edge.z != 0.0 {
                let fraction = -(start.z - ground) / edge.z;
                if (0.0..=1.0).contains(&fraction) {
                    *end = start + edge * fraction;
                }
            }
        }
        let low = corners.into_iter().fold(corners[0], Vec3::min);
        let high = corners.into_iter().fold(corners[0], Vec3::max);
        Self {
            center: (high + low) * 0.5,
            extent: (high - low) * 0.5,
        }
    }

    pub(crate) fn contains(&self, position: [f32; 3], radius: f32) -> bool {
        (Vec3::from_array(position) - self.center)
            .abs()
            .cmple(self.extent + radius)
            .all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perspective_camera_extents_follow_source_axes_scale_and_display_aspect() {
        let terrain = crate::world::terrain::tests::terrain().unwrap();
        let camera = Transform::from_xyz(1.0, 2.0, -3.0);
        let mut projection = PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            aspect_ratio: 1.0,
            near: 1.0,
            far: 4.0,
            ..Default::default()
        };
        // The observer is at native (10, 30, 20), facing +Y. The two lower
        // edges reach terrain Z=0 at Y=50; the upper edges reach Y=70, Z=60.
        let bounds = terrain.particle_view_bounds(&camera, &projection);
        assert!(bounds.contains([50., 70., 60.], 0.));
        assert!(!bounds.contains([51., 70., 60.], 0.));
        assert!(!bounds.contains([10., 39., 20.], 0.));
        assert!(!bounds.contains([10., 50., -1.], 0.));
        projection.aspect_ratio = 2.0;
        let wide = terrain.particle_view_bounds(&camera, &projection);
        assert!(wide.contains([90., 70., 60.], 0.));
        assert!(!wide.contains([91., 70., 60.], 0.));
    }

    #[test]
    fn clipped_far_edges_keep_radius_at_the_terrain_and_view_boundaries() {
        let corners = [
            Vec3::new(-1., 1., 3.),
            Vec3::new(1., 1., 3.),
            Vec3::new(-1., 1., 5.),
            Vec3::new(1., 1., 5.),
            Vec3::new(-9., 9., -5.),
            Vec3::new(9., 9., -5.),
            Vec3::new(-9., 9., 5.),
            Vec3::new(9., 9., 5.),
        ];
        let bounds = ParticleViewBounds::clip_to_ground(corners, 1.);
        assert!(bounds.contains([0., 5., 0.], 1.));
        assert!(!bounds.contains([0., 5., -0.01], 1.));
        assert!(bounds.contains([10., 10., 6.], 1.));
        assert!(!bounds.contains([10.01, 10., 6.], 1.));
    }
}
