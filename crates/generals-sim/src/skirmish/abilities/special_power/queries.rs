//! Native `Player::getOrStartSpecialPowerReadyFrame` can insert from const UI queries.
//! Record those between-frame observations separately from deterministic logic calls.
use crate::skirmish::Skirmish;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Query {
    pub(super) owner: usize,
    pub(super) name: String,
    pub(super) ready: u32,
}

#[derive(Default)]
pub(in crate::skirmish) struct Queries {
    pub(super) pending: Vec<Query>,
    pub(super) read_only: bool,
}

impl Skirmish {
    /// Drain lazy insertions made since the previous logic boundary.
    pub fn take_shared_power_queries(&mut self) -> Vec<Query> {
        std::mem::take(&mut self.shared_power_queries.pending)
    }

    /// Discard deterministic logic observations and isolate replay-viewer queries.
    pub fn set_replay_power_queries(&mut self, read_only: bool) {
        self.shared_power_queries.pending.clear();
        self.shared_power_queries.read_only = read_only;
    }

    /// Apply recorded native lazy insertions before the next logic frame.
    /// # Errors
    /// Rejects invalid owners, definitions, frames, duplicate queries or existing timers.
    pub fn apply_shared_power_queries(&mut self, queries: &[Query]) -> Result<(), &'static str> {
        let mut unique = std::collections::BTreeSet::new();
        for query in queries {
            if query.owner >= self.players.len()
                || query.ready != self.update_frame()
                || !unique.insert((query.owner, &query.name))
                || self.players[query.owner]
                    .special_power_ready
                    .contains_key(&query.name)
                || !self.catalog.iter().any(|kind| {
                    kind.special_powers
                        .iter()
                        .any(|power| power.timer.shared && power.name == query.name)
                })
            {
                return Err("Invalid replay shared special-power query");
            }
        }
        for query in queries {
            self.players[query.owner]
                .special_power_ready
                .insert(query.name.clone(), query.ready);
        }
        Ok(())
    }
}
