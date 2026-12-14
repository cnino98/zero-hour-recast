//! `Drawable::calcPhysicsXformThrust` and `applyPhysicsXform`, SH 2bfaea60.
use super::Clock;
use crate::skirmish_data::{definition, field, locomotor, scalar};
use bevy::prelude::{Component, Quat, Transform};
use generals_assets::content::{ContentFile, Declaration};
use std::error::Error;

pub struct Rules {
    roll: f32,
    rate: f32,
    minimum: f32,
    maximum: f32,
}

impl Rules {
    pub(super) fn load(
        files: &[ContentFile],
        object: &Declaration,
    ) -> Result<Option<Self>, Box<dyn Error>> {
        let names = locomotor::normal_set(&object.lines)?;
        let mut result = None;
        for name in names {
            let source = definition(files, "Locomotor", name)?;
            if field(&source.lines, 0, "Appearance")
                .map(scalar)
                .transpose()?
                != Some("THRUST")
            {
                continue;
            }
            if result.is_some() {
                return Err(
                    "multiple thrust locomotor surfaces require their active source selection"
                        .into(),
                );
            }
            // LocomotorTemplate parses these four fields as Real, not angles.
            result = Some(Self {
                roll: locomotor::signed_real(&source.lines, 0, "ThrustRoll", 0.0)?,
                rate: locomotor::signed_real(&source.lines, 0, "ThrustWobbleRate", 0.0)?,
                minimum: locomotor::signed_real(&source.lines, 0, "ThrustMinWobble", 0.0)?,
                maximum: locomotor::signed_real(&source.lines, 0, "ThrustMaxWobble", 0.0)?,
            });
        }
        Ok(result)
    }
}

#[derive(Component, serde::Serialize, serde::Deserialize)]
pub struct State {
    angles: [f32; 3],
    previous: [f32; 3],
    rising: bool,
    sync: Option<u32>,
}

impl State {
    pub(super) fn valid_saved(&self) -> bool {
        self.angles
            .iter()
            .chain(&self.previous)
            .all(|value| value.is_finite())
    }

    pub(crate) const fn new() -> Self {
        Self {
            angles: [0.0; 3],
            previous: [0.0; 3],
            rising: true,
            sync: None,
        }
    }

    fn advance(&mut self, rules: &Rules) {
        if rules.rate != 0.0 {
            let double_rate = rules.rate * 2.0;
            let step = if self.rising {
                if self.angles[0] < rules.maximum - double_rate {
                    rules.rate
                } else {
                    rules.rate / 2.0
                }
            } else if self.angles[0] >= rules.minimum + double_rate {
                -rules.rate
            } else {
                -(rules.rate / 2.0)
            };
            self.angles[0] += step;
            self.angles[2] += step;
            if self.rising && self.angles[0] >= rules.maximum {
                self.rising = false;
            } else if !self.rising && self.angles[0] <= rules.minimum {
                self.rising = true;
            }
        }
        if rules.roll != 0.0 {
            self.angles[1] += rules.roll;
        }
        for angle in &mut self.angles {
            if angle.abs() < 1e-20 {
                *angle = 0.0;
            }
        }
    }

    pub(crate) fn apply(
        &mut self,
        rules: &Rules,
        clock: &Clock,
        paused: bool,
        transform: &mut Transform,
    ) {
        if clock.frame_milliseconds() != 0
            && !paused
            && self.sync != Some(clock.committed_milliseconds())
        {
            self.previous = self.angles;
            self.advance(rules);
            if self.sync != Some(clock.previous_sync_milliseconds()) {
                self.previous = self.angles;
            }
            self.sync = Some(clock.committed_milliseconds());
        }
        let [pitch, roll, yaw] = std::array::from_fn(|axis| {
            let delta = (self.angles[axis] - self.previous[axis]) * clock.logic_frame_phase();
            self.previous[axis] + delta
        });
        transform.rotation *= Quat::from_rotation_z(-pitch)
            * Quat::from_rotation_x(-roll)
            * Quat::from_rotation_y(yaw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thrust_wobble_uses_half_steps_at_turnaround_and_keeps_roll_unbounded() {
        let rules = Rules {
            roll: 0.25,
            rate: 0.125,
            minimum: -0.25,
            maximum: 0.25,
        };
        let mut state = State::new();
        let expected = [
            0.0625_f32, 0.125, 0.1875, 0.25, 0.125, 0.0, -0.125, -0.1875, -0.25,
        ];
        for pitch in expected {
            state.advance(&rules);
            assert_eq!(state.angles[0].to_bits(), pitch.to_bits());
            assert_eq!(state.angles[2].to_bits(), pitch.to_bits());
        }
        assert_eq!(state.angles[1].to_bits(), 2.25_f32.to_bits());
        assert!(state.rising);
    }
}
