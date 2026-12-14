//! Native polling and wrapping income/power interval arithmetic.
use crate::skirmish::{Faction, Skirmish};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Timing {
    pub initialized: bool,
    pub low_money_before_supply: bool,
    pub had_power: bool,
    pub next_update: u32,
    pub power_out_since: u32,
    pub maximum_power_out: u32,
}

impl Timing {
    pub const fn new() -> Self {
        Self {
            initialized: false,
            low_money_before_supply: false,
            had_power: false,
            next_update: 30,
            power_out_since: 0,
            maximum_power_out: 0,
        }
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn update_academy(&mut self) {
        let now = self.update_frame();
        for owner in 0..self.players.len() {
            if !self.occupied[owner]
                || self.players[owner].faction.base() == Faction::Civilian
                || self.players[owner].academy.timing.next_update < now
            {
                continue;
            }
            // Pinned AcademyStats::update tests nextUpdateFrame >= now.
            self.players[owner].academy.timing.next_update = now.wrapping_add(30);
            if !self.players[owner].academy.timing.initialized {
                let objects: Vec<_> = self
                    .entities
                    .iter()
                    .enumerate()
                    .filter_map(|(id, actor)| (actor.owner == owner && actor.alive()).then_some(id))
                    .collect();
                for id in objects {
                    self.academy_produced(id);
                }
                self.players[owner].academy.timing.initialized = true;
            }
            let player = &mut self.players[owner];
            let powered = player.has_sufficient_power(self.tick);
            let timing = &mut player.academy.timing;
            // findDozerCommandSet receives its output pointer by value; native
            // m_supplyCenterTemplate stays null and the cost falls back to1000.
            if player.academy.production.supply_centers == 0 && player.cash < 1000 {
                timing.low_money_before_supply = true;
            }
            if powered != timing.had_power {
                if powered {
                    timing.maximum_power_out = timing
                        .maximum_power_out
                        .max(now.wrapping_sub(timing.power_out_since));
                } else {
                    timing.power_out_since = now;
                }
                timing.had_power = powered;
            }
        }
    }
}
