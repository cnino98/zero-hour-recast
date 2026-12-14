//! `AcademyStats::recordProduction`, including the initial owned-object census.
use crate::skirmish::{Skirmish, UnitType};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Production {
    pub supply_centers: u32,
    pub peons: u32,
    pub gatherers: u32,
    pub heroes: u32,
    pub secondary_income: u32,
    pub disguisable: u32,
    pub last_military: u32,
    pub maximum_military_idle: u32,
    pub facilities: u8,
    pub early_buildings: u8,
}

pub(in crate::skirmish) const STRATEGY: u8 = 1;
pub(in crate::skirmish) const TUNNEL: u8 = 2;
pub(in crate::skirmish) const STRATEGY_CHOSEN: u8 = 4;

impl Production {
    pub const fn new() -> Self {
        Self {
            supply_centers: 0,
            peons: 0,
            gatherers: 0,
            heroes: 0,
            secondary_income: 0,
            disguisable: 0,
            last_military: 0,
            maximum_military_idle: 0,
            facilities: 0,
            early_buildings: 0,
        }
    }
    fn record(&mut self, unit: &UnitType, now: u32) {
        let kind = |name| unit.kind_of.iter().any(|flag| flag == name);
        if kind("FS_SUPPLY_CENTER") {
            self.supply_centers = self.supply_centers.wrapping_add(1);
        }
        if kind("DOZER") {
            self.peons = self.peons.wrapping_add(1);
        }
        if (kind("INFANTRY") || kind("VEHICLE")) && !kind("DOZER") && !kind("HARVESTER") {
            self.maximum_military_idle = self
                .maximum_military_idle
                .max(now.wrapping_sub(self.last_military));
            self.last_military = now;
        }
        if kind("HARVESTER") {
            self.gatherers = self.gatherers.wrapping_add(1);
        }
        if kind("HERO") {
            self.heroes = self.heroes.wrapping_add(1);
        }
        if kind("FS_STRATEGY_CENTER") {
            self.facilities |= STRATEGY;
        }
        if unit
            .contain
            .as_ref()
            .is_some_and(|contain| contain.tunnel.is_some())
        {
            self.facilities |= TUNNEL;
        }
        if kind("MONEY_HACKER") || kind("FS_BLACK_MARKET") || kind("FS_SUPPLY_DROPZONE") {
            self.secondary_income = self.secondary_income.wrapping_add(1);
        }
        for (name, deadline, bit) in [
            ("FS_BARRACKS", 300 * 30, 1),
            ("FS_WARFACTORY", 600 * 30, 2),
            ("FS_ADVANCED_TECH", 900 * 30, 4),
        ] {
            if kind(name) && now <= deadline {
                self.early_buildings |= bit;
            }
        }
        if kind("DISGUISER") {
            self.disguisable = self.disguisable.wrapping_add(1);
        }
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn academy_produced(&mut self, id: usize) {
        let actor = &self.entities[id];
        let now = self.update_frame();
        self.players[actor.owner]
            .academy
            .production
            .record(&self.catalog[actor.type_index], now);
    }
}
