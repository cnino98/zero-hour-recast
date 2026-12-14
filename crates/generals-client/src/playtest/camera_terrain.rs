//! `SuperHackers` `W3DView::getHeightAroundPos` and updateCameraTransform.
//! One render unit corresponds to `MAP_XY_FACTOR` (ten native world units).
use bevy::prelude::*;

const PIVOT_RADIUS: f32 = 4.0;
const NEAR_CLIP: f32 = 1.0;

/// SH `W3DView::updateCameraClipPlanes`: project the actual terrain draw rectangle.
/// The represented ordinary and shell cameras retain native FXPitch=1.
pub(super) fn clip_far(
    terrain: &crate::world::terrain::Terrain,
    eye: Vec3,
    target: Vec3,
    draw_entire: bool,
) -> f32 {
    if draw_entire {
        return 100_000.0 * crate::content::world_data::SOURCE_TO_RENDER;
    }
    projected_far(terrain.draw_region(), terrain.minimum_height(), eye, target)
}

fn projected_far(region: [[f32; 2]; 2], minimum: f32, eye: Vec3, target: Vec3) -> f32 {
    let direction = (target - eye).normalize();
    let direction = [direction.x, -direction.z, direction.y];
    let position =
        [eye.x, -eye.z, eye.y].map(|value| value * crate::content::world_data::RENDER_TO_SOURCE);
    let center = [
        (region[0][0] + region[1][0]) * 0.5,
        (region[0][1] + region[1][1]) * 0.5,
        minimum - 1.0,
    ];
    let delta = [
        center[0] - position[0],
        center[1] - position[1],
        center[2] - position[2],
    ];
    let projection = [
        delta[0] * direction[0],
        delta[1] * direction[1],
        delta[2] * direction[2],
    ];
    let distance = ((projection[0] + projection[1]) + projection[2]).abs();
    let dx = (region[1][0] - region[0][0]) * 0.5;
    let dy = (region[1][1] - region[0][1]) * 0.5;
    let radius = (dx * direction[0]).abs() + (dy * direction[1]).abs();
    (distance + radius).max(0.0) * crate::content::world_data::SOURCE_TO_RENDER
}

fn around(sample: &impl Fn(Vec2) -> f32, p: Vec2, r: f32) -> f32 {
    (sample(p)
        + sample(p + Vec2::new(r, -r))
        + sample(p + Vec2::new(-r, -r))
        + sample(p + Vec2::new(r, r))
        + sample(p + Vec2::new(-r, r)))
        / 5.0
}

pub(super) fn height(sample: impl Fn(Vec2) -> f32, pivot: Vec2) -> f32 {
    around(&sample, pivot, PIVOT_RADIUS)
}

pub(super) fn look_at_height(
    sample: impl Fn(Vec2) -> f32,
    pivot: Vec2,
    height: f32,
    shake: Vec2,
    offset: Vec3,
) -> (Vec3, Vec3) {
    let shaken = pivot + shake;
    let mut target = Vec3::new(shaken.x, height, -shaken.y);
    let mut eye = target + offset;
    let minimum = around(&sample, Vec2::new(eye.x, -eye.z), NEAR_CLIP) + NEAR_CLIP;
    let lift = (minimum - eye.y).max(0.0);
    eye.y += lift;
    target.y += lift;
    (eye, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ridge_at_eye_lifts_both_endpoints_without_tilting_camera() {
        let ground = |p: Vec2| {
            if p.y <= -9.0 {
                50.0
            } else if p.x.to_bits() == 4.0_f32.to_bits() && p.y.to_bits() == 4.0_f32.to_bits() {
                10.0
            } else {
                0.0
            }
        };
        let (eye, target) = look_at_height(
            ground,
            Vec2::ZERO,
            height(ground, Vec2::ZERO),
            Vec2::ZERO,
            Vec3::new(0.0, 20.0, 10.0),
        );
        assert_eq!(eye, Vec3::new(0.0, 51.0, 10.0));
        assert_eq!(target, Vec3::new(0.0, 31.0, 0.0));
        let (_, target) = look_at_height(
            ground,
            Vec2::ZERO,
            height(ground, Vec2::ZERO),
            Vec2::ZERO,
            Vec3::new(0.0, 20.0, 2.0),
        );
        assert_eq!(target.y.to_bits(), 2.0_f32.to_bits());
    }

    #[test]
    fn clip_plane_includes_native_below_ground_bias_and_oblique_rectangle_edge() {
        let region = [[0.0, 0.0], [1000.0, 800.0]];
        let down = projected_far(
            region,
            0.0,
            Vec3::new(50.0, 60.0, -40.0),
            Vec3::new(50.0, 0.0, -40.0),
        );
        assert_eq!(down.to_bits(), 0x4270_6667); // native601 converted to render units
        // Source direction (0,4/5,-3/5): center projection820.6 plus edge320.
        let oblique = projected_far(
            region,
            0.0,
            Vec3::new(50.0, 30.0, 40.0),
            Vec3::new(50.0, 0.0, 0.0),
        );
        assert!((oblique - 114.06).abs() <= 0.000_02);
    }
}
