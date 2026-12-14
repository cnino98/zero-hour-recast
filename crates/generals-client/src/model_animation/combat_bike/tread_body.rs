//! `Drawable::calcPhysicsXformTreads`: terrain and crushing body suspension.
use super::{DrawMotion, FRAC_PI_2, PI, Suspension, Wheels, dot};
use crate::model_animation::playback::Random;

// Fixed source geometry/visual dynamics, in original world units and WW3D syncs.
const OVERLAP_SHRINK_FACTOR: f32 = 0.8;
const FLATTENED_OBJECT_HEIGHT: f32 = 0.5;
const LEAVE_OVERLAP_PITCH_KICK: f32 = PI / 128.0;
const OVERLAP_ROUGH_VIBRATION_FACTOR: f32 = 5.0;
const MAX_ROUGH_VIBRATION: f32 = 0.5;
const OVERLAP_SURFACE_SLOPE: f32 = 0.2;
const OVERLAP_FALL_ACCELERATION: f32 = 0.2;

impl Wheels {
    pub(super) fn suspend_treads(
        &mut self,
        rules: &Suspension,
        motion: &DrawMotion,
        random: &mut Random,
    ) {
        let (normal, overlap_height) = self.overlap_surface(motion, random);
        let direction = [motion.facing.cos(), motion.facing.sin()];
        let lateral = [-direction[1], direction[0]];
        let grounded = motion.overlap.is_some() || self.overlap_height <= 0.0;
        let pitch = self.update_pitch(
            rules,
            motion,
            direction,
            dot([normal[0], normal[1]], direction) * FRAC_PI_2,
            grounded,
        );
        let roll = self.update_roll(
            rules,
            motion,
            lateral,
            dot([normal[0], normal[1]], lateral) * FRAC_PI_2,
            grounded,
        );
        if overlap_height > self.overlap_height {
            self.overlap_height = overlap_height;
            self.overlap_velocity = 0.0;
        }
        let height = self.overlap_height / 2.0;
        if self.overlap_height > 0.0 {
            self.overlap_velocity -= OVERLAP_FALL_ACCELERATION;
            self.overlap_height += self.overlap_velocity;
        }
        if self.overlap_height <= 0.0 {
            self.overlap_height = 0.0;
            self.overlap_velocity = 0.0;
        }
        self.chassis.totals = [pitch, roll, height];
    }

    fn overlap_surface(&mut self, motion: &DrawMotion, random: &mut Random) -> ([f32; 3], f32) {
        let Some(overlap) = &motion.overlap else {
            if motion.previous_overlap.is_some() && self.overlap_height > 0.0 {
                self.pitch_rate += LEAVE_OVERLAP_PITCH_KICK;
            }
            return (motion.normal, 0.0);
        };
        let [dx, dy] = overlap.offset;
        let squared_x = dx * dx;
        let squared_y = dy * dy;
        let squared = squared_x + squared_y;
        let radius = overlap.combined_radius * OVERLAP_SHRINK_FACTOR;
        if squared >= radius * radius {
            return (motion.normal, 0.0);
        }
        let distance = squared.sqrt();
        let amount = (1.0 - distance / radius).clamp(0.0, 1.0);
        let [vx, vy, _] = motion.velocity;
        let velocity_x = vx * vx;
        let velocity_y = vy * vy;
        let rough =
            ((velocity_x + velocity_y) * OVERLAP_ROUGH_VIBRATION_FACTOR).min(MAX_ROUGH_VIBRATION);
        let height = if overlap.flat {
            FLATTENED_OBJECT_HEIGHT
        } else {
            overlap.height
        };
        let up = normalize([random.real(-rough, rough), random.real(-rough, rough), 1.0]);
        if amount < FLATTENED_OBJECT_HEIGHT && !overlap.flat {
            let surface = [dx / distance, dy / distance, OVERLAP_SURFACE_SLOPE];
            (
                normalize(cross(cross(surface, up), surface)),
                height * 2.0 * amount,
            )
        } else {
            (up, height)
        }
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let positive = [a[1] * b[2], a[2] * b[0], a[0] * b[1]];
    let negative = [a[2] * b[1], a[0] * b[2], a[1] * b[0]];
    std::array::from_fn(|axis| positive[axis] - negative[axis])
}

fn normalize(value: [f32; 3]) -> [f32; 3] {
    let squares = value.map(|value| value * value);
    let length = (squares[0] + squares[1] + squares[2]).sqrt();
    if length == 0.0 {
        value
    } else {
        value.map(|value| value / length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use generals_sim::skirmish::combat_bike::DrawOverlap;

    fn rules() -> Suspension {
        Suspension {
            four_wheels: true,
            treads: true,
            wheel_offsets: false,
            bounce: 0.0,
            roll_stiffness: 0.1,
            roll_damping: 0.0,
            lateral_acceleration: 0.0,
            pitch_stiffness: 0.1,
            pitch_damping: 0.0,
            axial_damping: 1.0,
            acceleration_pitch: 0.0,
            pitch_limits: [-1.0, 1.0],
            wheel_extension: 0.0,
            wheel_turn: 0.0,
        }
    }

    fn motion(flat: bool) -> DrawMotion {
        DrawMotion {
            overlap: Some(DrawOverlap {
                offset: [12.0, 0.0],
                combined_radius: 20.0,
                height: 10.0,
                flat,
            }),
            previous_overlap: None,
            facing: 0.0,
            radii: [12.0, 6.0],
            max_speed: 2.0,
            velocity: [0.0; 3],
            acceleration: [0.0; 2],
            normal: [0.0, 0.0, 1.0],
            altitude: 0.0,
            airborne: false,
            motive: true,
            turning: 0,
            backwards: false,
            locomotor_set: generals_sim::skirmish::locomotor_set::NORMAL,
            surface: 0,
        }
    }

    #[test]
    fn tread_crushing_raises_half_height_and_leaving_overlap_kicks_without_ground_spring() {
        let mut wheels = Wheels::new();
        let mut random = Random::new(0);
        let mut motion = motion(true);
        wheels.suspend_treads(&rules(), &motion, &mut random);
        assert_eq!(wheels.chassis.totals[2].to_bits(), 0.25_f32.to_bits());
        assert_eq!(wheels.overlap_height.to_bits(), 0.3_f32.to_bits());
        motion.overlap = None;
        motion.previous_overlap = Some(0);
        wheels.suspend_treads(&rules(), &motion, &mut random);
        assert_eq!(
            wheels.chassis.totals[0].to_bits(),
            (std::f32::consts::PI / 128.0).to_bits()
        );
        assert_eq!(wheels.chassis.totals[2].to_bits(), 0.15_f32.to_bits());
        assert_eq!(wheels.overlap_height.to_bits(), 0.0_f32.to_bits());
        // Zero planar speed produces equal random bounds and consumes no RNG.
        assert_eq!(random.index(4), Random::new(0).index(4));
    }

    #[test]
    fn approaching_unflattened_overlap_changes_original_surface_normal() {
        let mut wheels = Wheels::new();
        let mut random = Random::new(0);
        let motion = motion(false);
        let (normal, height) = wheels.overlap_surface(&motion, &mut random);
        assert_eq!(height.to_bits(), 5.0_f32.to_bits());
        // Surface direction (1,0,0.2) with vertical up produces (-0.2,0,1).
        let length = 1.04_f32.sqrt();
        assert_eq!(
            normal.map(f32::to_bits),
            [-0.2_f32 / length, 0.0, 1.0 / length].map(f32::to_bits)
        );
        wheels.suspend_treads(&rules(), &motion, &mut random);
        assert_eq!(wheels.chassis.totals[2].to_bits(), 2.5_f32.to_bits());
        assert!(wheels.chassis.totals[0] < 0.0);
    }
}
