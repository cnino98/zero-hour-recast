//! Original `DynamicGeometryInfoUpdate` delay, inclusive endpoints and reversal.
use num_traits::ToPrimitive;

#[derive(serde::Serialize)]
pub struct Rules {
    pub delay: u32,
    /// Height, major radius, minor radius, in source order.
    pub initial: [f32; 3],
    pub final_size: [f32; 3],
    pub transition: u32,
    pub reverse: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct State {
    delay: u32,
    elapsed: u32,
    finished: bool,
    reversed: bool,
}

impl State {
    pub(super) const fn new(rules: &Rules) -> Self {
        Self {
            delay: if rules.delay > 0 { rules.delay } else { 1 },
            elapsed: 0,
            finished: false,
            reversed: false,
        }
    }

    /// Updates the native geometry, returning `None` while delayed or finished.
    pub(super) fn update(&mut self, rules: &Rules) -> Option<[f32; 3]> {
        if self.finished {
            return None;
        }
        if self.delay > 0 {
            self.delay -= 1;
            if self.delay > 0 {
                return None;
            }
        }
        let (initial, end) = if self.reversed {
            (rules.final_size, rules.initial)
        } else {
            (rules.initial, rules.final_size)
        };
        let ratio = self.elapsed.to_f32().expect("native unsigned frame")
            / rules.transition.to_f32().expect("native unsigned duration");
        let geometry = std::array::from_fn(|axis| {
            let delta = ratio * (end[axis] - initial[axis]);
            initial[axis] + delta
        });
        self.elapsed = self.elapsed.wrapping_add(1);
        if self.elapsed > rules.transition {
            if rules.reverse && !self.reversed {
                self.reversed = true;
                self.elapsed = 0;
            } else {
                self.finished = true;
            }
        }
        Some(geometry)
    }

    pub(super) const fn started(&self) -> bool {
        self.delay == 0
    }

    pub(super) const fn reversed(&self) -> bool {
        self.reversed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_delay_and_both_transition_endpoints_precede_the_reverse_leg() {
        let rules = Rules {
            delay: 2,
            initial: [10.0, 1.0, 0.0],
            final_size: [10.0, 90.0, 0.0],
            transition: 2,
            reverse: true,
        };
        let mut state = State::new(&rules);
        assert!(state.update(&rules).is_none());
        assert!(!state.started());
        for expected in [1.0_f32, 45.5, 90.0, 90.0, 45.5, 1.0] {
            let actual = state.update(&rules).unwrap();
            assert_eq!(actual[1].to_bits(), expected.to_bits());
        }
        assert!(state.started());
        assert!(state.reversed());
        assert!(state.update(&rules).is_none());
    }

    #[test]
    fn zero_initial_delay_still_updates_once_before_changing_the_authored_size() {
        let rules = Rules {
            delay: 0,
            initial: [1.0, 2.0, 3.0],
            final_size: [7.0, 8.0, 9.0],
            transition: 1,
            reverse: false,
        };
        let mut state = State::new(&rules);
        assert_eq!(
            state.update(&rules).unwrap().map(f32::to_bits),
            rules.initial.map(f32::to_bits)
        );
        assert_eq!(
            state.update(&rules).unwrap().map(f32::to_bits),
            rules.final_size.map(f32::to_bits)
        );
        assert!(state.update(&rules).is_none());
        assert!(!state.reversed());
    }
}
