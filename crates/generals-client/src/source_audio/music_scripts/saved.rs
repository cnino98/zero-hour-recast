//! `ScriptEngine::xfer` retains active rules, counters and countdown timers.
use super::{Action, Condition, Counter, Program};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Deserialize)]
pub struct Saved {
    active: Vec<bool>,
    counters: BTreeMap<String, Counter>,
    object_counts: BTreeMap<String, i32>,
}

impl Program {
    pub(in crate::source_audio) fn capture(&self, current: bool) -> Saved {
        Saved {
            active: if current {
                self.active.clone()
            } else {
                vec![true; self.rules.len()]
            },
            counters: if current {
                self.counters.clone()
            } else {
                BTreeMap::new()
            },
            object_counts: if current {
                self.object_counts.clone()
            } else {
                BTreeMap::new()
            },
        }
    }

    pub(in crate::source_audio) fn validate_saved(&self, saved: &Saved) -> Result<(), String> {
        if saved.active.len() != self.rules.len()
            || saved
                .active
                .iter()
                .zip(&self.rules)
                .any(|(&active, rule)| !active && !rule.one_shot)
        {
            return Err("Invalid saved result script activation".into());
        }
        let actions: Vec<_> = self
            .rules
            .iter()
            .flat_map(|rule| rule.actions.iter().chain(&rule.otherwise))
            .collect();
        for (name, counter) in &saved.counters {
            let known = actions.iter().any(|action| match action {
                Action::Counter(key, _) => key == name && !counter.countdown,
                Action::Timer(key, _) => key == name && counter.countdown && counter.value >= -1,
                _ => false,
            });
            if !known {
                return Err("Invalid saved result script counter".into());
            }
        }
        let counted: BTreeSet<_> = self
            .rules
            .iter()
            .flat_map(|rule| rule.conditions.iter().flatten())
            .filter_map(|condition| match condition {
                Condition::Lost(name) => Some(name),
                _ => None,
            })
            .collect();
        if saved
            .object_counts
            .iter()
            .any(|(name, count)| *count < 0 || !counted.contains(name))
        {
            return Err("Invalid saved music object counter".into());
        }
        Ok(())
    }

    pub(in crate::source_audio) fn restore(&mut self, saved: Saved) {
        self.active = saved.active;
        self.counters = saved.counters;
        self.object_counts = saved.object_counts;
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Condition, Counter, Program};
    use crate::{
        persistence::{decode_value, encode_value},
        source_audio::music_scripts::Rule,
    };
    use std::collections::BTreeMap;

    #[test]
    fn script_checkpoint_rejects_foreign_rules_and_counters_without_reset_fallback() {
        let mut program = Program {
            rules: vec![Rule {
                competitive: false,
                one_shot: false,
                conditions: vec![vec![Condition::Lost("Factory".into())]],
                actions: vec![Action::Timer("Declare".into(), 180)],
                otherwise: vec![],
            }],
            active: vec![true],
            counters: BTreeMap::new(),
            object_counts: BTreeMap::new(),
        };
        program.counters.insert(
            "Declare".into(),
            Counter {
                value: 17,
                countdown: true,
            },
        );
        let mut saved = decode_value(&encode_value(&program.capture(true)).unwrap()).unwrap();
        program.validate_saved(&saved).unwrap();
        saved.active.clear();
        assert!(program.validate_saved(&saved).is_err());
        saved = program.capture(true);
        saved.active[0] = false;
        assert!(program.validate_saved(&saved).is_err());
        saved = program.capture(true);
        saved.counters.insert(
            "Foreign".into(),
            Counter {
                value: 0,
                countdown: false,
            },
        );
        assert!(program.validate_saved(&saved).is_err());
        saved = program.capture(true);
        saved.object_counts.insert("Factory".into(), -1);
        assert!(program.validate_saved(&saved).is_err());
        saved = program.capture(false);
        assert!(saved.counters.is_empty());
        assert!(saved.object_counts.is_empty());
        program.validate_saved(&saved).unwrap();
    }
}
