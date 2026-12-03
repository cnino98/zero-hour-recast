//! `AISkirmishPlayer::getAiEnemy/acquireEnemy` (150-frame source cadence).
// AISkirmishPlayer avoids piling onto another AI target and de-prioritizes crippled opponents.
const SHARED_TARGET_DISTANCE_PENALTY: f32 = 250_000.0;
const CRIPPLED_ENEMY_DISTANCE_FACTOR: f32 = 0.5;

// AISkirmishPlayer enemy acquisition initial range and retaliation preference.
const INITIAL_ENEMY_DISTANCE: f32 = 1_000_000.0;
const RETALIATION_DISTANCE_BONUS: f32 = 625.0;

const ENEMY_RECHECK_FRAMES: u64 = 150;
use super::OpponentRules;
use crate::skirmish::{Skirmish, movement::distance_squared};

impl Skirmish {
    pub(super) fn ai_enemy(&mut self, owner: usize) -> Option<usize> {
        let opponent = self.opponents.get(owner)?.as_ref()?;
        if self.tick < opponent.state.next_enemy_check {
            return opponent.state.enemy;
        }
        let current = opponent.state.enemy;
        let center = opponent.state.base_center;
        let rules = std::sync::Arc::clone(&opponent.rules);
        // Player::getCurrentEnemy recursively calls other AI getAiEnemy. Advance
        // the deadline before acquisition, so cycles observe cached candidates.
        self.opponents[owner].as_mut()?.state.next_enemy_check = self.tick + ENEMY_RECHECK_FRAMES;
        if current
            .is_some_and(|enemy| self.player_active(enemy) && !in_bad_shape(self, &rules, enemy))
        {
            return current;
        }
        let mut best = None;
        let mut best_distance = INITIAL_ENEMY_DISTANCE.powi(2);
        for candidate in 0..self.slots.len() {
            if !self.enemies(owner, candidate)
                || !self.player_active(candidate)
                || !self
                    .entities
                    .iter()
                    .any(|entity| entity.owner == candidate && entity.alive())
            {
                continue;
            }
            let mut distance = if in_bad_shape(self, &rules, candidate) {
                INITIAL_ENEMY_DISTANCE.powi(2) * CRIPPLED_ENEMY_DISTANCE_FACTOR
            } else {
                distance_squared(center, structure_center(self, candidate))
            };
            for other in 0..self.slots.len() {
                // The source excludes candidate index i, not querying AI index.
                if other == candidate {
                    continue;
                }
                let enemy = self.ai_enemy(other);
                if enemy == Some(candidate) {
                    distance += SHARED_TARGET_DISTANCE_PENALTY;
                }
                if enemy == Some(owner) {
                    distance = (distance - RETALIATION_DISTANCE_BONUS).max(0.0);
                }
            }
            if distance < best_distance {
                best_distance = distance;
                best = Some(candidate);
            }
        }
        if let Some(enemy) = best {
            let state = &mut self.opponents[owner].as_mut()?.state;
            state.enemy = Some(enemy);
            state.enemy_start = self.start_positions[enemy].unwrap_or(0);
        }
        self.opponents[owner].as_ref()?.state.enemy
    }
}

fn in_bad_shape(game: &Skirmish, rules: &OpponentRules, owner: usize) -> bool {
    let mut units = false;
    let mut facility = false;
    for entity in &game.entities {
        if entity.owner != owner || !entity.alive() {
            continue;
        }
        let unit = &game.catalog[entity.type_index];
        units |= !unit.kind.is_building();
        facility |= rules.build_facilities.contains(&unit.name);
    }
    !units || !facility
}

pub(super) fn structure_center(game: &Skirmish, owner: usize) -> [f32; 2] {
    let bounds = super::powers::structure_bounds(game, owner);
    let sums = [bounds[0][0] + bounds[1][0], bounds[0][1] + bounds[1][1]];
    sums.map(|sum| sum * 0.5)
}
