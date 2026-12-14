//! `SuperHackers` 2bfaea60 `ScoreKeeper`, `VictoryConditions` and `Player::killPlayer`.
// ScoreKeeper object credits and ScriptActions terminal-screen delay.
const SCORE_PER_OBJECT: u32 = 100;
const END_GAME_DELAY_FRAMES: u64 = 120;

use crate::skirmish::Skirmish;

/// Native player-owned advice counters already produced by gameplay.
#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct AcademyStats {
    pub actions: crate::skirmish::academy::Actions,
    pub production: crate::skirmish::academy::production::Production,
    pub timing: crate::skirmish::academy::timing::Timing,
    pub special_powers_used: u32,
    pub units_entered_tunnel: u32,
    pub mines_cleared: u32,
    pub researched_radar: bool,
    pub buildings_captured: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ScoreKeeper {
    pub objects_built: std::collections::BTreeMap<String, u32>,
    pub units_built: u32,
    pub units_lost: u32,
    pub units_destroyed: u32,
    pub buildings_built: u32,
    pub buildings_lost: u32,
    pub buildings_destroyed: u32,
    pub money_earned: u32,
    pub money_spent: u32,
}

impl ScoreKeeper {
    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            objects_built: std::collections::BTreeMap::new(),
            units_built: 0,
            units_lost: 0,
            units_destroyed: 0,
            buildings_built: 0,
            buildings_lost: 0,
            buildings_destroyed: 0,
            money_earned: 0,
            money_spent: 0,
        }
    }

    /// Native score used to order the skirmish result rows.
    #[must_use]
    pub const fn calculate_score(&self) -> u32 {
        // Object::scoreTheKill credits destroyed objects only to an enemy;
        // destroyed objects do not include allied or neutral casualties. Preserve
        // the 32-bit native Int arithmetic; ScoreScreen interprets its signed key.
        self.units_built
            .wrapping_add(self.buildings_built)
            .wrapping_add(self.units_destroyed)
            .wrapping_add(self.buildings_destroyed)
            .wrapping_mul(SCORE_PER_OBJECT)
            .wrapping_add(self.money_earned)
    }
}

impl Skirmish {
    /// `ScriptActions::doVictory`/`doDefeat` disable input and start 120 logic frames.
    pub const fn start_end_game_timer(&mut self) {
        self.end_game_at = Some(self.tick + END_GAME_DELAY_FRAMES);
    }

    pub(in crate::skirmish) fn record_built(&mut self, id: usize) {
        let entity = &self.entities[id];
        let unit = &self.catalog[entity.type_index];
        if !unit.scoring.create {
            return;
        }
        let statistics = &mut self.players[entity.owner].statistics;
        let built = statistics
            .objects_built
            .entry(unit.name.clone())
            .or_default();
        *built = built.wrapping_add(1);
        if unit.kind.is_building() {
            statistics.buildings_built += 1;
        } else {
            statistics.units_built += 1;
        }
    }

    pub(in crate::skirmish) fn record_kill(&mut self, killer: usize, victim: usize) {
        let Some(killer) = self.entities.get(killer) else {
            return;
        };
        self.record_player_kill(killer.owner, victim);
    }

    pub(in crate::skirmish) fn record_player_kill(&mut self, owner: usize, victim: usize) {
        let victim = &self.entities[victim];
        let unit = &self.catalog[victim.type_index];
        if victim.under_construction() || unit.progression.ignored_in_gui || !unit.scoring.destroy {
            return;
        }
        let statistics = &mut self.players[victim.owner].statistics;
        if unit.kind.is_building() {
            statistics.buildings_lost += 1;
        } else {
            statistics.units_lost += 1;
        }
        if self.enemies(owner, victim.owner) {
            let statistics = &mut self.players[owner].statistics;
            if unit.kind.is_building() {
                statistics.buildings_destroyed += 1;
            } else {
                statistics.units_destroyed += 1;
            }
        }
    }

    pub(in crate::skirmish) fn update_victory(&mut self) {
        // GameLogic inserts MultiplayerScripts only when more than one team is
        // occupied. An Open/Closed opponent slot is a sandbox, without end scripts.
        let first = self.slots.iter().position(|slot| slot.occupied);
        if first.is_none_or(|first| !(0..self.slots.len()).any(|other| self.enemies(first, other)))
        {
            return;
        }
        let defeated: Vec<_> = (0..self.slots.len())
            .map(|owner| {
                self.occupied[owner]
                    && (self.defeated[owner]
                        || !self.entities.iter().any(|entity| {
                            entity.owner == owner
                                && entity.alive()
                                && self.catalog[entity.type_index].scoring.victory
                        }))
            })
            .collect();
        // Latch the surviving alliance BEFORE killing eliminated players' units.
        // SuperHackers' fix also awards victory to already-defeated allies.
        let survivor =
            (0..self.slots.len()).find(|&owner| self.occupied[owner] && !defeated[owner]);
        if self.ended_at.is_none()
            && survivor.is_none_or(|winner| {
                !(0..self.slots.len()).any(|owner| {
                    self.occupied[owner] && !defeated[owner] && !self.allied(owner, winner)
                })
            })
        {
            self.outcome = survivor;
            self.ended_at = Some(self.tick);
        }
        // Player::killPlayer uses ordinary object death. Projectile components
        // retire with their objects; WeaponStore keeps pending delayed damage.
        for (owner, defeated) in defeated.into_iter().enumerate() {
            if !defeated || self.defeated[owner] {
                continue;
            }
            self.reveal_defeated_player(owner);
            self.kill_defeated_player(owner);
            self.players[owner].cash = 0;
        }
        self.update_visibility();
    }

    fn evacuate_defeated_team(&mut self, team: usize) {
        // Team::evacuateTeam first collects containers in intrusive member order.
        // Removal can transfer an emptied civilian building to its original team.
        let containers: Vec<_> = self
            .team_membership
            .team_objects(team)
            .iter()
            .copied()
            .filter(|&id| {
                self.entities[id].exists()
                    && !self.entities[id].is_effectively_dead()
                    && !self.passengers(id).is_empty()
            })
            .collect();
        for id in containers {
            self.remove_all_contained(id);
        }
    }

    fn kill_defeated_player(&mut self, owner: usize) {
        // Player::killPlayer evacuates every team before marking the player dead;
        // Team::killTeam evacuates again, then snapshots its current membership.
        // Allied passengers survive; this player's ejected units are still killed.
        for team in self.team_membership.player_teams(owner) {
            self.evacuate_defeated_team(team);
        }
        self.defeated[owner] = true;
        for team in self.team_membership.player_teams(owner) {
            self.evacuate_defeated_team(team);
            let objects: Vec<_> = self
                .team_membership
                .team_objects(team)
                .iter()
                .copied()
                .filter(|&id| self.entities[id].alive())
                .collect();
            for id in objects {
                if self.catalog[self.entities[id].type_index]
                    .maintenance
                    .has_kind(crate::skirmish::MaintenanceRules::TECH_BUILDING)
                {
                    self.transfer_maintenance_owner(id, self.neutral_owner());
                    continue;
                }
                // Object::kill preserves body admission and its already-dead guard:
                // an earlier member's death weapon may have killed this entry.
                self.kill_object(id, crate::skirmish::DeathType::Normal);
            }
        }
    }
}

#[cfg(test)]
mod tests;

impl Skirmish {
    pub(in crate::skirmish) fn record_special_power_used(&mut self, id: usize, ordinal: usize) {
        let actor = &self.entities[id];
        if self.catalog[actor.type_index].special_powers[ordinal].academy_classification
            == "ACT_SUPERPOWER"
        {
            let used = &mut self.players[actor.owner].academy.special_powers_used;
            *used = used.wrapping_add(1);
        }
    }
}
