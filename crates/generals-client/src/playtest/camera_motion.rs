//! SH `W3DView::zoomCameraToDesiredHeight` / movePivotToGround / buildCameraPosition.
use crate::content::world_data::{CameraSettings, RENDER_TO_SOURCE, SOURCE_TO_RENDER};
use bevy::prelude::*;
use num_traits::ToPrimitive;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct State {
    // Native coordinates preserve source thresholds and scalar evaluation order.
    pivot: Option<f32>,
    zoom: f32,
    pub(super) scroll: [f32; 2],
    margin: Option<f32>,
    after_scroll: bool,
    viewport: [u32; 2],
    rotation: Option<Rotation>,
}

impl State {
    pub(super) fn valid_saved(&self) -> bool {
        self.pivot.is_none_or(f32::is_finite)
            && self.zoom.is_finite()
            && self.scroll.iter().all(|value| value.is_finite())
            && self
                .margin
                .is_none_or(|margin| margin.is_finite() && margin >= 0.0)
            && self.rotation.as_ref().is_none_or(|rotation| {
                rotation.frame < 15 && rotation.start.is_finite() && rotation.end.is_finite()
            })
    }

    pub(super) const fn cancel_rotation(&mut self) {
        self.rotation = None;
    }
    pub(super) fn rotate_eighth_turn(&mut self, start: f32, clockwise: bool) {
        if self.rotation.is_none() {
            self.rotation = Some(Rotation {
                start,
                end: start
                    + if clockwise {
                        std::f32::consts::FRAC_PI_4
                    } else {
                        -std::f32::consts::FRAC_PI_4
                    },
                frame: 0,
            });
        }
    }
    pub(super) fn advance_rotation(&mut self, yaw: &mut f32) {
        if let Some(rotation) = &mut self.rotation {
            rotation.frame += 1;
            // CommandXlat's 500ms rotation at TheW3DFrameLengthInMsec=1000/30,
            // with ParabolicEase(100/500,400/500). Native increments once per view.
            let progress = f32::from(rotation.frame) / 15.0;
            let eased = eighth_turn_ease(progress);
            let delta = (rotation.end - rotation.start) * eased;
            *yaw = angle(rotation.start + delta);
            if rotation.frame >= 15 {
                *yaw = angle(rotation.end);
                self.rotation = None;
            }
        }
    }

    pub(super) const fn invalidate_bounds(&mut self) {
        self.margin = None;
    }

    // W3DView::lookAt/resetPivotToGround retain user zoom and cancel scripted rotation.
    pub(super) fn look_at(&mut self, ground: f32) {
        self.pivot = Some(ground * RENDER_TO_SOURCE);
        self.margin = None;
        self.rotation = None;
    }

    pub(super) fn reset(&mut self, terrain_height: f32, distance: f32, settings: &CameraSettings) {
        let pivot = terrain_height * RENDER_TO_SOURCE;
        self.pivot = Some(pivot);
        let distance = distance * RENDER_TO_SOURCE;
        let maximum = settings.max_height * RENDER_TO_SOURCE;
        self.zoom = (pivot + distance) / (pivot + maximum);
        self.margin = None;
    }

    pub(super) fn advance(
        &mut self,
        focus: &mut Vec2,
        distance: f32,
        settings: &CameraSettings,
        ratio: f32,
        ground: f32,
    ) {
        if self.pivot.is_none() {
            self.reset(ground, distance, settings);
        }
        let pivot = self.pivot.expect("initialized camera pivot");
        let ground = ground * RENDER_TO_SOURCE;
        let maximum = settings.max_height * RENDER_TO_SOURCE;
        let offset_z = pivot + maximum;
        let altitude = offset_z * self.zoom;
        let current_height = altitude - ground;
        let squared = [
            self.scroll[0] * self.scroll[0],
            self.scroll[1] * self.scroll[1],
        ];
        let scrolling = squared[0] + squared[1];
        let is_scrolling = scrolling > f32::EPSILON;
        let within_height = current_height >= settings.min_height * RENDER_TO_SOURCE
            && (current_height <= settings.max_height * RENDER_TO_SOURCE
                || matches!(
                    settings.height_limit,
                    crate::content::world_data::HeightLimit::Unrestricted
                ));
        if !is_scrolling
            || scrolling < settings.scroll_cutoff * settings.scroll_cutoff
            || !within_height
        {
            let factor = (settings.adjust_speed * ratio).min(1.0);
            let distance = distance * RENDER_TO_SOURCE;
            let desired_zoom = (pivot + distance) / offset_z;
            let adjustment = desired_zoom - self.zoom;
            let mut changed = if adjustment.abs() >= 0.001 {
                let change = adjustment * factor;
                self.zoom += change;
                true
            } else {
                false
            };
            let difference = ground - pivot;
            if difference.abs() > 0.1 {
                let change = difference * factor;
                self.pivot = Some(pivot + change);
                let offset = self.offset(settings) * RENDER_TO_SOURCE;
                if offset.y.abs() > 0.1 {
                    let pitch = (offset.y.abs() / offset.length()).asin();
                    let strength = ((pitch - 15_f32.to_radians())
                        / (30_f32.to_radians() - 15_f32.to_radians()))
                    .clamp(0.0, 1.0);
                    // Intersections at the old pivot and sampled ground, in source XY.
                    let delta = Vec2::new(-offset.x, offset.z) * (difference / offset.y);
                    *focus += delta * strength * factor * SOURCE_TO_RENDER;
                }
                changed = true;
            }
            if changed {
                if is_scrolling {
                    self.after_scroll = true;
                } else {
                    self.margin = None;
                }
            }
        }
        if self.after_scroll && !is_scrolling {
            self.after_scroll = false;
            self.margin = None;
        }
    }

    pub(super) fn height(&self) -> f32 {
        self.pivot.unwrap_or(0.0) * SOURCE_TO_RENDER
    }

    pub(super) fn offset(&self, settings: &CameraSettings) -> Vec3 {
        // View.h fixes the reference pitch at 37.5 degrees, independently of the
        // configured/user pitch. Rotate before applying native heightScale.
        let pivot = self.pivot.unwrap_or(0.0);
        let maximum = settings.max_height * RENDER_TO_SOURCE;
        let z = (pivot + maximum) * self.zoom;
        let y = -(z / 37.5_f32.to_radians().tan());
        let (pitch_sin, pitch_cos) = (settings.pitch - 37.5_f32.to_radians()).sin_cos();
        let y_cos = y * pitch_cos;
        let z_sin = z * pitch_sin;
        let negative_y_sin = -y * pitch_sin;
        let z_cos = z * pitch_cos;
        let pitched_y = y_cos + z_sin;
        let pitched_z = negative_y_sin + z_cos;
        let scale = 1.0 - pivot / z;
        let (sine, cosine) = settings.yaw.sin_cos();
        Vec3::new(-pitched_y * sine, pitched_z, -pitched_y * cosine) * scale * SOURCE_TO_RENDER
    }

    pub(super) fn margin(
        &mut self,
        offset: Vec3,
        half_fov: f32,
        extent: Vec2,
        viewport: UVec2,
    ) -> f32 {
        if self.viewport != viewport.to_array() {
            self.viewport = viewport.to_array();
            self.margin = None;
        }
        *self.margin.get_or_insert_with(|| {
            let horizontal = Vec2::new(offset.x, offset.z).length();
            let pitch = offset.y.atan2(horizontal);
            let bottom = offset.y / (pitch + half_fov).tan();
            ((horizontal - bottom).abs() * 0.85)
                .min(extent.x * 0.5)
                .min(extent.y * 0.5)
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Rotation {
    start: f32,
    end: f32,
    frame: u8,
}

fn eighth_turn_ease(progress: f32) -> f32 {
    let out = 1.0_f32 - 400.0 / 500.0;
    let input = (100.0_f32 / 500.0).min(out);
    let velocity = 1.0 + out - input;
    if progress < input {
        let squared = progress * progress;
        squared / (velocity * input)
    } else if progress <= out {
        let advance = 2.0 * f64::from(progress - input);
        ((f64::from(input) + advance) / f64::from(velocity))
            .to_f32()
            .expect("bounded source easing")
    } else {
        let constant_advance = 2.0 * f64::from(out - input);
        let decelerating_advance = 2.0 * f64::from(progress - out);
        ((f64::from(input)
            + constant_advance
            + (decelerating_advance + f64::from(out * out) - f64::from(progress * progress))
                / f64::from(1.0 - out))
            / f64::from(velocity))
        .to_f32()
        .expect("bounded source easing")
    }
}

#[derive(Default)]
pub struct Pointer {
    pub(super) right: Option<Vec2>,
    pub(super) middle: Option<(Vec2, f32, f64)>,
}

// W3DView::normAngle delegates to WWMath::Normalize_Angle (wwmath.h671).
// Preserve its separate binary32 steps and [-PI, PI) boundary convention.
pub(super) fn angle(value: f32) -> f32 {
    let turns = ((value + std::f32::consts::PI) / std::f32::consts::TAU).floor();
    let complete_turns = std::f32::consts::TAU * turns;
    value - complete_turns
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_angle_keeps_in_range_negative_bits_and_half_open_pi_boundary() {
        // Exact binary32 inputs/outputs of native PI=3.141592654f,
        // TWO_PI=6.283185308f and angle-TWO_PI*floor((angle+PI)/TWO_PI).
        for (input, expected) in [
            (0x0000_0000, 0x0000_0000),
            (0x8000_0000, 0x8000_0000),
            (0x3f00_0000, 0x3f00_0000),
            (0xbf00_0000, 0xbf00_0000),
            (0xbec9_0fdb, 0xbec9_0fdb),
            (0x4049_0fdb, 0xc049_0fdb),
            (0xc049_0fdb, 0xc049_0fdb),
            (0x40c9_0fdb, 0x0000_0000),
            (0xc0c9_0fdb, 0x0000_0000),
            (0x4049_0fdc, 0xc049_0fda),
            (0xc049_0fdc, 0x4049_0fda),
        ] {
            assert_eq!(angle(f32::from_bits(input)).to_bits(), expected);
        }
    }

    fn settings() -> CameraSettings {
        CameraSettings {
            observer_position: [50.0; 2],
            pitch: 37.5_f32.to_radians(),
            yaw: 0.0,
            min_height: 10.0,
            max_height: 31.0,
            viewport_height: 0.8,
            adjust_cliffs: false,
            three_way_blends: false,
            time_of_day: "Morning".into(),
            horizontal_scroll: 1.0,
            vertical_scroll: 1.0,
            scroll_factor: 0.5,
            adjust_speed: 0.3,
            scroll_cutoff: 50.0,
            rotate_speed: 0.1,
            height_limit: crate::content::world_data::HeightLimit::Enforced,
            draw_entire_terrain: false,
            default_yaw: 0.0,
            default_pitch: 37.5_f32.to_radians(),
        }
    }
    #[test]
    fn control_keypad_rotation_retains_native_fifteen_view_updates_and_saved_easing() {
        let mut state = State::default();
        let mut yaw = 0.0;
        state.rotate_eighth_turn(yaw, true);
        state.advance_rotation(&mut yaw);
        assert!((yaw.to_degrees() - 1.0).abs() < 0.00001);
        for _ in 1..7 {
            state.advance_rotation(&mut yaw);
        }
        let mut restored: State =
            crate::persistence::decode_value(&crate::persistence::encode_value(&state).unwrap())
                .unwrap();
        let mut resumed_yaw = yaw;
        for _ in 7..15 {
            state.advance_rotation(&mut yaw);
            restored.advance_rotation(&mut resumed_yaw);
            assert_eq!(yaw.to_bits(), resumed_yaw.to_bits());
        }
        assert_eq!(yaw.to_bits(), std::f32::consts::FRAC_PI_4.to_bits());
        assert!(state.rotation.is_none());
    }
    #[test]
    fn fast_pan_keeps_pivot_then_rest_settles_and_repositions_toward_high_ground() {
        let rules = settings();
        let mut state = State::default();
        let mut focus = Vec2::ZERO;
        state.advance(&mut focus, 31.0, &rules, 1.0, 0.0);
        state.scroll = [100.0, 0.0];
        state.advance(&mut focus, 31.0, &rules, 1.0, 10.0);
        assert_eq!(
            state.height().to_bits(),
            0.0_f32.to_bits(),
            "fast scrolling remains within native height constraints"
        );
        state.scroll = [0.0; 2];
        state.advance(&mut focus, 31.0, &rules, 1.0, 10.0);
        assert!((state.height() - 3.0).abs() < 0.00001);
        assert!(focus.x.abs() < 0.00001);
        // Independent ray intersection: 100 native height / tan(37.5), then 30% adjustment.
        assert!((focus.y - 3.909_676).abs() < 0.00002);
        assert!((state.offset(&rules).y - 31.0).abs() < 0.00001);
    }
    #[test]
    fn zoom_settling_uses_source_fraction_and_snapshot_continues_exactly() {
        let rules = settings();
        let mut state = State::default();
        let mut focus = Vec2::ZERO;
        state.advance(&mut focus, 31.0, &rules, 1.0, 0.0);
        state.advance(&mut focus, 10.0, &rules, 1.0, 0.0);
        assert!((state.offset(&rules).y - 24.7).abs() < 0.00001);
        let bytes = crate::persistence::encode_value(&state).unwrap();
        let mut restored: State = crate::persistence::decode_value(&bytes).unwrap();
        let mut other_focus = focus;
        for frame in 0_u16..60 {
            let height = f32::from(frame) * 0.2;
            state.advance(&mut focus, 18.0, &rules, 0.5, height);
            restored.advance(&mut other_focus, 18.0, &rules, 0.5, height);
            assert_eq!(focus, other_focus);
            assert_eq!(state.offset(&rules), restored.offset(&rules));
        }
    }
}
