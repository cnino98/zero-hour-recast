//! AI runtime state rebinds verified installed rules instead of embedding copies.
use super::{Opponent, OpponentRules, Skirmish, State};
use bincode::Options;
use serde::{Deserialize, Serialize, Serializer, ser::Error};
use std::sync::Arc;

fn digest(rules: &OpponentRules) -> Result<[u8; 32], bincode::Error> {
    let bytes = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_little_endian()
        .with_limit(crate::skirmish::persistence::MAX_BYTES)
        .serialize(rules)?;
    Ok(*blake3::hash(&bytes).as_bytes())
}

pub(super) fn rules<S: Serializer>(
    rules: &Arc<OpponentRules>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    digest(rules)
        .map_err(S::Error::custom)?
        .serialize(serializer)
}

#[derive(Deserialize)]
pub(in crate::skirmish) struct Saved {
    rules: [u8; 32],
    state: State,
}

impl Saved {
    pub(in crate::skirmish) fn restore(
        self,
        baseline: &Skirmish,
        owner: usize,
    ) -> Result<Opponent, &'static str> {
        let rules = baseline
            .opponents
            .get(owner)
            .and_then(Option::as_ref)
            .map(|opponent| &opponent.rules)
            .or(baseline.opponent_rules.as_ref())
            .ok_or("Saved AI has no installed rule binding")?;
        if digest(rules).map_err(|_| "Installed AI rule graph exceeds the save format")?
            != self.rules
        {
            return Err("Saved AI rules differ from the installed owner binding");
        }
        Ok(Opponent {
            rules: Arc::clone(rules),
            state: self.state,
        })
    }
}

impl Opponent {
    pub(in crate::skirmish) fn validate_saved(
        &self,
        game: &Skirmish,
        owner: usize,
    ) -> Result<(), &'static str> {
        let state = &self.state;
        let data = self
            .rules
            .factions
            .get(state.faction)
            .ok_or("Invalid saved AI faction")?;
        if state.owner != owner
            || owner >= game.players.len()
            || state.enemy.is_some_and(|id| id >= game.players.len())
            || !state.base_center.iter().all(|value| value.is_finite())
            || !state.structure_timer.is_finite()
            || !state.team_timer.is_finite()
            || state.scripts.len() != data.scripts.len()
            || state.groups.len() != data.groups.len()
            || state
                .build_queue
                .iter()
                .chain(&state.ready_queue)
                .any(|&id| id >= state.requests.len())
            || state.team_prototypes.len() != data.teams.len()
            || !game.team_membership.valid_saved_ai_references(
                &state.team_prototypes,
                state.teams.iter().filter_map(|team| team.native_instance),
            )
        {
            return Err("Invalid saved AI owner, script state or request queue");
        }
        for team in &state.teams {
            // AISkirmishPlayer's collector and bridge-repair production requests
            // use ad-hoc teams with no TeamTemplate or per-script state. Only
            // authored teams created by teams/recruitment own that script array.
            let script_count = team.template.map_or(0, |_| data.scripts.len());
            if team.members.iter().any(|&id| id >= game.entities.len())
                || team.template.is_some_and(|id| id >= data.teams.len())
                || team.scripts.len() != script_count
                || team
                    .pending_sequences
                    .iter()
                    .any(|&id| id >= data.scripts.len())
                || team.sequence.is_some_and(|(script, instruction)| {
                    data.scripts
                        .get(script)
                        .is_none_or(|script| instruction > script.actions.len())
                })
            {
                return Err("Invalid saved AI team or script continuation");
            }
        }
        for request in &state.requests {
            if request.team >= state.teams.len()
                || request
                    .reinforcement_unit
                    .is_some_and(|id| id >= game.entities.len())
                || request.orders.iter().any(|order| {
                    order.type_index >= game.catalog.len()
                        || order.producer.is_some_and(|id| id >= game.entities.len())
                })
            {
                return Err("Invalid saved AI production request");
            }
        }
        if state.buildings.iter().any(|building| {
            building.object.is_some_and(|id| id >= game.entities.len())
                || !building.position.iter().all(|value| value.is_finite())
                || !building.angle.is_finite()
        }) {
            return Err("Invalid saved AI building");
        }
        Ok(())
    }
}
