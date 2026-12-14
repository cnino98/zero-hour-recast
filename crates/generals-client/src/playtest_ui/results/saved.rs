//! Persist the visible result notice and its independent native close timer.
use super::{ResultAction, ResultsScreen};
use crate::playtest::Match;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Saved {
    elapsed: Option<u32>,
    message: Option<ResultAction>,
    local_defeat_shown: bool,
    close_at: Option<u64>,
}

impl Saved {
    pub(crate) fn validate(&self, battle: &Match) -> Result<(), String> {
        if self.elapsed.is_some_and(|elapsed| elapsed > 120)
            || (self.elapsed.is_some() && battle.simulation.end_game_at.is_none())
            || self.close_at.is_some_and(|deadline| {
                deadline
                    .checked_sub(120)
                    .is_none_or(|start| start > battle.simulation.tick)
            })
            || (matches!(self.message, Some(ResultAction::LocalDefeat)) && !self.local_defeat_shown)
        {
            return Err("Invalid saved result notice".into());
        }
        Ok(())
    }
}

impl ResultsScreen {
    pub(crate) fn capture(&self, generation: u32) -> Saved {
        if self.generation != generation {
            return Saved::default();
        }
        Saved {
            elapsed: self.elapsed,
            message: self.message,
            local_defeat_shown: self.local_defeat_shown,
            close_at: self.close_at,
        }
    }

    pub(crate) fn restore(&mut self, saved: Saved, generation: u32) {
        self.generation = generation;
        self.elapsed = saved.elapsed;
        self.message = saved.message;
        self.local_defeat_shown = saved.local_defeat_shown;
        self.close_at = saved.close_at;
        self.rows.clear();
        self.advice = None;
        self.recorded = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{ResultAction, ResultsScreen, Saved};
    use crate::persistence::{decode_value, encode_value};

    #[test]
    fn restored_local_notice_keeps_its_deadline_and_later_observer_result() {
        let mut screen = ResultsScreen {
            generation: 1,
            recorded: None,
            advice: None,
            elapsed: None,
            message: None,
            local_defeat_shown: false,
            close_at: None,
            rows: vec![],
        };
        screen.show(ResultAction::LocalDefeat, 200);
        let bytes = encode_value(&screen.capture(1)).unwrap();
        let saved: Saved = decode_value(&bytes).unwrap();
        screen.restore(saved, 2);
        screen.close_expired(319);
        assert!(screen.local_defeat());
        screen.close_expired(320);
        assert!(!screen.local_defeat());
        screen.show(ResultAction::Defeat, 500);
        screen.elapsed = Some(0);
        assert!(screen.observer_quit());
        assert!(!screen.banner(false));
        screen.restore(Saved::default(), 3);
        assert!(!screen.local_defeat_shown);
    }
}
