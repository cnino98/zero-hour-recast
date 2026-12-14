//! `W3DView::moveCameraTo/setupWaypointPath/moveAlongWaypointPath`. Shell actions
//! use the ordinary two-waypoint path, including its deferred final-frame snap.
use bevy::prelude::*;
use num_traits::ToPrimitive;

pub(super) struct Movement {
    points: [Vec3; 4],
    angles: [f32; 2],
    duration: f32,
    elapsed: f32,
    distance: f32,
    length: f32,
    ease: Ease,
}

impl Movement {
    pub(super) fn new(
        position: Vec3,
        angle: f32,
        mut destination: Vec3,
        ground: f32,
        milliseconds: i32,
        ease: [f32; 2],
    ) -> Self {
        let delta = destination.truncate() - position.truncate();
        let length = native_length(delta).max(1.0);
        destination.z = ground;
        let mut before = position;
        before.x -= delta.x;
        before.y -= delta.y;
        let mut after = destination;
        after.x += delta.x;
        after.y += delta.y;
        let duration = milliseconds
            .max(1)
            .to_f32()
            .expect("native duration fits float");
        Self {
            points: [before, position, destination, after],
            // setupWaypointPath overwrites cameraAngle[1] with current angle,
            // then copies that into its final slot for a two-point move.
            angles: [angle; 2],
            duration,
            elapsed: 0.0,
            distance: 0.0,
            length,
            ease: Ease::new(ease[0] / duration, ease[1] / duration),
        }
    }

    pub(super) fn look_toward(&mut self, target: Vec3) {
        // Last-point quadratic sample is the final waypoint (the endpoint is
        // padded linearly by setupWaypointPath). Preserve source arithmetic.
        let start = midpoint(self.points[1], self.points[2]);
        let middle = self.points[2];
        let end = midpoint(self.points[2], self.points[3]);
        let result = quadratic(start, middle, end, 0.5);
        let direction = target.truncate() - result.truncate();
        let length = native_length(direction);
        if length < 0.1 {
            return;
        }
        let mut angle = (direction.x / length).clamp(-1.0, 1.0).acos();
        if direction.y < 0.0 {
            angle = -angle;
        }
        angle -= std::f32::consts::FRAC_PI_2;
        self.angles[1] = super::super::camera_motion::angle(angle);
    }

    /// Returns true only when the native scripted movement state is removed.
    pub(super) fn advance(
        &mut self,
        milliseconds: f32,
        position: &mut Vec3,
        yaw: &mut f32,
    ) -> bool {
        self.elapsed += milliseconds;
        if self.elapsed > self.duration {
            *position = self.points[2];
            *yaw = self.angles[1];
            return true;
        }
        let progress = self.ease.at(self.elapsed / self.duration);
        let previous = self.ease.at((self.elapsed - milliseconds) / self.duration);
        let advance = (progress - previous) * self.length;
        self.distance += advance;
        if self.distance >= self.length {
            // RTS_GENERALS=0 uses >=. It ends the path on the following view
            // update without submitting a new pose on this boundary frame.
            self.duration = 0.0;
            return false;
        }
        let factor = self.distance / self.length;
        let first = 1.0 - factor;
        let second = 1.0 - first;
        let mut angle = self.angles[0];
        if self.angles[1] - angle > std::f32::consts::PI {
            angle += std::f32::consts::TAU;
        }
        if self.angles[1] - angle < -std::f32::consts::PI {
            angle -= std::f32::consts::TAU;
        }
        let from = angle * first;
        let to = self.angles[1] * second;
        let angle = super::super::camera_motion::angle(from + to);
        let delta = super::super::camera_motion::angle(angle - *yaw);
        *yaw += delta;
        let (start, middle, end, t) = if factor < 0.5 {
            (
                midpoint(self.points[0], self.points[1]),
                self.points[1],
                midpoint(self.points[1], self.points[2]),
                factor + 0.5,
            )
        } else {
            (
                midpoint(self.points[1], self.points[2]),
                self.points[2],
                midpoint(self.points[2], self.points[3]),
                factor - 0.5,
            )
        };
        *position = quadratic(start, middle, end, t);
        let start_z = self.points[1].z * first;
        let end_z = self.points[2].z * second;
        position.z = start_z + end_z;
        false
    }
}

// Source performs binary32 products/addition before sqrt, without hypot rescaling.
fn native_length(point: Vec2) -> f32 {
    let x_squared = point.x * point.x;
    let y_squared = point.y * point.y;
    (x_squared + y_squared).sqrt()
}

fn midpoint(mut first: Vec3, second: Vec3) -> Vec3 {
    first.x += second.x;
    first.y += second.y;
    first.x /= 2.0;
    first.y /= 2.0;
    first
}
fn quadratic(start: Vec3, middle: Vec3, end: Vec3, factor: f32) -> Vec3 {
    let mut result = start;
    // Keep source interpolation products rounded before the ordered additions.
    let x = factor * (end.x - start.x);
    let y = factor * (end.y - start.y);
    result.x += x;
    result.y += y;
    let x_curve = (1.0 - factor) * factor * (middle.x - end.x + middle.x - start.x);
    let y_curve = (1.0 - factor) * factor * (middle.y - end.y + middle.y - start.y);
    result.x += x_curve;
    result.y += y_curve;
    result
}

struct Ease {
    input: f32,
    output: f32,
}
impl Ease {
    fn new(input: f32, output: f32) -> Self {
        let output = (1.0 - output).clamp(0.0, 1.0);
        Self {
            input: input.clamp(0.0, 1.0).min(output),
            output,
        }
    }
    fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let velocity = 1.0 + self.output - self.input;
        if t < self.input {
            return t * t / (velocity * self.input);
        }
        // Native unsuffixed 2.0 promotes these expressions to double.
        let result = if t <= self.output {
            let distance = 2.0 * f64::from(t - self.input);
            f64::from(self.input) + distance
        } else {
            let distance = 2.0 * f64::from(self.output - self.input);
            let remaining = 2.0 * f64::from(t - self.output);
            let curve = (remaining + f64::from(self.output * self.output) - f64::from(t * t))
                / f64::from(1.0 - self.output);
            f64::from(self.input) + distance + curve
        };
        (result / f64::from(velocity))
            .to_f32()
            .expect("bounded native easing")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_waypoint_native_path_retains_fractional_time_and_defers_endpoint_snap() {
        let mut position = Vec3::new(100.0, 200.0, 10.0);
        let mut yaw = 0.0;
        let mut path = Movement::new(
            position,
            yaw,
            Vec3::new(200.0, 200.0, 0.0),
            30.0,
            1000,
            [0.0; 2],
        );
        path.look_toward(Vec3::new(300.0, 200.0, 0.0));
        assert!(!path.advance(250.0, &mut position, &mut yaw));
        assert_eq!(position, Vec3::new(125.0, 200.0, 15.0));
        assert_eq!(
            yaw.to_bits(),
            (-std::f32::consts::FRAC_PI_2 * 0.25).to_bits()
        );
        assert!(!path.advance(750.0, &mut position, &mut yaw));
        assert_eq!(
            position,
            Vec3::new(125.0, 200.0, 15.0),
            "native segment boundary retains previous submitted pose"
        );
        assert!(path.advance(0.125, &mut position, &mut yaw));
        assert_eq!(position, Vec3::new(200.0, 200.0, 30.0));
        assert_eq!(yaw.to_bits(), (-std::f32::consts::FRAC_PI_2).to_bits());
    }
}
