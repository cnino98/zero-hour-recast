//! Fixed `WeaponTemplate::processHistoricDamage` shared by every copy of a weapon.
#[derive(serde::Serialize)]
pub struct Rules {
    pub frames: u32,
    pub count: usize,
    pub radius: f32,
    pub weapon: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Hit {
    frame: u32,
    position: [f32; 2],
    trigger: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct History {
    hits: std::collections::VecDeque<Hit>,
    trigger: u32,
}

impl History {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            hits: std::collections::VecDeque::new(),
            trigger: 0,
        }
    }

    /// Returns whether this impact fires the authored historical bonus weapon.
    pub fn impact(&mut self, rules: &Rules, now: u32, position: [f32; 2]) -> bool {
        if rules.count == 0 {
            return false;
        }
        let expiration = now.wrapping_sub(rules.frames);
        while self.hits.front().is_some_and(|hit| hit.frame <= expiration) {
            self.hits.pop_front();
        }
        self.trigger = self.trigger.wrapping_add(1);
        let needed = rules.count - 1;
        if self.hits.len() >= needed {
            let squared = rules.radius * rules.radius;
            let mut count = 0;
            for hit in &mut self.hits {
                let delta = [position[0] - hit.position[0], position[1] - hit.position[1]];
                let terms = delta.map(|value| value * value);
                if terms[0] + terms[1] <= squared {
                    hit.trigger = self.trigger;
                    count += 1;
                    if count == needed {
                        self.hits.retain(|hit| hit.trigger != self.trigger);
                        return true;
                    }
                }
            }
        }
        self.hits.push_back(Hit {
            frame: now,
            position,
            trigger: 0,
        });
        false
    }
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules {
            frames: 90,
            count: 3,
            radius: 20.0,
            weapon: "FirestormSmallCreationWeapon".into(),
        }
    }

    #[test]
    fn fixed_firestorm_consumes_only_matching_history_and_not_the_triggering_hit() {
        let rules = rules();
        let mut history = History::new();
        assert!(!history.impact(&rules, 100, [0.0, 0.0]));
        assert!(!history.impact(&rules, 101, [200.0, 0.0]));
        assert!(!history.impact(&rules, 102, [0.0, 0.0]));
        assert!(history.impact(&rules, 103, [20.0, 0.0]));
        assert_eq!(history.hits.len(), 1);
        assert!(!history.impact(&rules, 104, [200.0, 0.0]));
        assert!(history.impact(&rules, 105, [200.0, 0.0]));
        assert!(history.hits.is_empty());
    }

    #[test]
    fn expiration_is_inclusive_and_failed_partial_matches_remain_available() {
        let rules = rules();
        let mut history = History::new();
        assert!(!history.impact(&rules, 100, [0.0, 0.0]));
        assert!(!history.impact(&rules, 101, [100.0, 0.0]));
        assert!(!history.impact(&rules, 102, [0.0, 0.0]));
        assert!(!history.impact(&rules, 190, [0.0, 0.0]));
        assert!(history.impact(&rules, 191, [0.0, 0.0]));
        assert!(history.hits.is_empty());
    }

    #[test]
    fn source_unsigned_expiration_underflow_and_radius_boundary_are_preserved() {
        let rules = rules();
        let mut history = History::new();
        for frame in 0..3 {
            assert!(!history.impact(&rules, frame, [0.0, 0.0]));
        }
        assert_eq!(history.hits.len(), 1);
        let mut history = History::new();
        assert!(!history.impact(&rules, 100, [0.0, 0.0]));
        assert!(!history.impact(&rules, 101, [0.0, 0.0]));
        assert!(!history.impact(&rules, 102, [f32::from_bits(20.0_f32.to_bits() + 1), 0.0]));
        assert!(history.impact(&rules, 103, [20.0, 0.0]));
        assert_eq!(history.hits.len(), 1);
    }
}
