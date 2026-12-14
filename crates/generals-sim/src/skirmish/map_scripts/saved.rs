//! Reconstruct immutable script definitions before admitting mutable execution state.
use super::{Script, State};

impl State {
    pub(in crate::skirmish) fn definitions(&self) -> &[Script] {
        &self.scripts
    }

    pub(in crate::skirmish) fn restore_definitions(&mut self, baseline: &mut Self) {
        self.scripts = std::mem::take(&mut baseline.scripts);
    }

    pub(in crate::skirmish) fn validate_saved(&self, players: usize) -> Result<(), &'static str> {
        if self.active.len() != self.scripts.len()
            || self.next_evaluation.len() != self.scripts.len()
            || self.current_player.is_some()
            || self.rank_limit == Some(0)
        {
            return Err("Invalid saved script execution boundary or array length");
        }
        let groups: std::collections::BTreeSet<_> = self
            .scripts
            .iter()
            .filter_map(|script| script.group.as_ref().map(|group| &group.name))
            .collect();
        if groups.len() != self.groups.len()
            || self.groups.keys().any(|name| !groups.contains(name))
        {
            return Err("Saved script groups disagree with the mounted definitions");
        }
        if self
            .condition_players
            .iter()
            .any(|(&(script, branch, condition), owner)| {
                owner.is_some_and(|owner| owner >= players)
                    || self
                        .scripts
                        .get(script)
                        .and_then(|script| script.conditions.get(branch))
                        .and_then(|branch| branch.get(condition))
                        .is_none()
            })
        {
            return Err("Invalid saved script condition or player reference");
        }
        if self
            .topple_directions
            .iter()
            .any(|(_, direction)| !direction.iter().all(|value| value.is_finite()))
            || self.fade.as_ref().is_some_and(|fade| {
                ![fade.minimum, fade.maximum, fade.amount]
                    .into_iter()
                    .all(f32::is_finite)
            })
        {
            return Err("Nonfinite saved script effect state");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skirmish::{
        Skirmish,
        map_scripts::{Action, Condition, Group, ShellAction},
        persistence,
    };

    const NAME: &str = "Immutable authored script excluded from the save payload";
    fn game() -> Skirmish {
        let mut game = crate::skirmish::tests::game();
        game.install_map_scripts(vec![Script {
            owner: String::new(),
            name: NAME.into(),
            active: true,
            one_shot: false,
            difficulty: [true; 3],
            delay_frames: 0,
            subroutine: false,
            group: Some(Group {
                name: "Repeating".into(),
                active: true,
                subroutine: false,
            }),
            conditions: vec![vec![Condition::True]],
            actions: vec![Action::Shell(ShellAction::Increment("Count".into(), 1))],
            false_actions: Vec::new(),
        }]);
        game
    }

    #[test]
    fn snapshot_rebinds_original_scripts_and_rejects_malformed_execution_arrays() {
        let mut original = game();
        for _ in 0..4 {
            original.step();
        }
        let identity = persistence::identity(&original, [1; 32], [2; 32], [3; 32]).unwrap();
        let bytes = persistence::encode(&original, &identity).unwrap();
        assert!(
            !bytes
                .windows(NAME.len())
                .any(|part| part == NAME.as_bytes())
        );
        let mut restored = persistence::restore(&bytes, game(), &identity).unwrap();
        for _ in 0..12 {
            original.step();
            restored.step();
            assert_eq!(
                persistence::digest(&original).unwrap(),
                persistence::digest(&restored).unwrap()
            );
        }
        assert_eq!(restored.map_scripts.counters["Count"].value, 16);
        let mut different = game();
        different.map_scripts.scripts[0].name = "Different mounted script".into();
        assert!(persistence::restore(&bytes, different, &identity).is_err());
        for malformed in 0..4 {
            let mut invalid = game();
            match malformed {
                0 => {
                    invalid.map_scripts.active.clear();
                }
                1 => {
                    invalid.map_scripts.next_evaluation.clear();
                }
                2 => {
                    invalid.map_scripts.groups.clear();
                }
                _ => {
                    invalid
                        .map_scripts
                        .condition_players
                        .insert((0, 0, 5), Some(0));
                }
            }
            let bytes = persistence::encode(&invalid, &identity).unwrap();
            assert!(persistence::restore(&bytes, game(), &identity).is_err());
        }
    }

    #[test]
    fn authoritative_digest_includes_script_flags_ui_callbacks_and_rank_limit() {
        let mut game = game();
        let before = persistence::digest(&game).unwrap();
        game.map_scripts.flags.insert("AuthoredFlag".into(), true);
        let flag = persistence::digest(&game).unwrap();
        assert_ne!(flag, before);
        game.signal_ui_interaction("OptionsOpened");
        let callback = persistence::digest(&game).unwrap();
        assert_ne!(callback, flag);
        game.map_scripts.rank_limit = Some(2);
        assert_ne!(persistence::digest(&game).unwrap(), callback);
    }
}
