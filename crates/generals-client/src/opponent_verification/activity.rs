//! Observations from paid production and native events; no commands or AI-state changes.
use super::Skirmish;
use generals_sim::skirmish::ProductionItem;
use std::{collections::BTreeMap, error::Error};

pub(super) struct Activity {
    queued_research: BTreeMap<String, u64>,
    completed_research: BTreeMap<String, u64>,
    strategic_powers: BTreeMap<String, u64>,
    transports: BTreeMap<String, u64>,
}

impl Activity {
    pub(super) const fn new() -> Self {
        Self {
            queued_research: BTreeMap::new(),
            completed_research: BTreeMap::new(),
            strategic_powers: BTreeMap::new(),
            transports: BTreeMap::new(),
        }
    }

    pub(super) fn observe(&mut self, game: &Skirmish, owner: usize) {
        for actor in game.entities.iter().filter(|actor| actor.owner == owner) {
            let unit = &game.catalog[actor.type_index];
            for item in &actor.queue {
                if let ProductionItem::Upgrade(index) = item.item {
                    self.queued_research
                        .entry(unit.maintenance.research[index].name.clone())
                        .or_insert(game.tick);
                }
            }
            if actor.complete()
                && actor.loaded()
                && unit.kind_of.iter().any(|kind| kind == "TRANSPORT")
            {
                self.transports
                    .entry(unit.name.clone())
                    .or_insert(game.tick);
            }
        }
        for event in game
            .presentation
            .research_events
            .iter()
            .filter(|event| event.owner == owner)
        {
            let name = &game.catalog[event.type_index].maintenance.research[event.upgrade].name;
            self.completed_research
                .entry(name.clone())
                .or_insert(event.frame);
        }
        // These are the exact base-SCB SKIRMISH_FIRE_SPECIAL_POWER_AT_MOST_COST
        // arguments. Unit abilities (laser lock, capture, hacking) do not count.
        for event in game
            .special_power_triggers
            .iter()
            .filter(|event| event.owner == owner)
        {
            if matches!(
                event.power.as_str(),
                "SpecialPowerSpySatellite"
                    | "SuperweaponDaisyCutter"
                    | "SuperweaponSpectreGunship"
                    | "SuperweaponA10ThunderboltMissileStrike"
                    | "SuperweaponParadropAmerica"
                    | "SpecialPowerSpyDrone"
                    | "SuperweaponParticleUplinkCannon"
                    | "SuperweaponEMPPulse"
                    | "SuperweaponArtilleryBarrage"
                    | "SuperweaponClusterMines"
                    | "SuperweaponChinaCarpetBomb"
                    | "SuperweaponNeutronMissile"
                    | "SuperweaponRebelAmbush"
                    | "SuperweaponAnthraxBomb"
                    | "SuperweaponScudStorm"
            ) {
                self.strategic_powers
                    .entry(event.power.clone())
                    .or_insert(game.tick);
            }
        }
    }

    pub(super) fn report(&self, owner: usize) {
        println!(
            "AI {owner} natural activity (first 30Hz frames): research queued {:?}; research completed {:?}; strategic powers {:?}; occupied transports {:?}; completed loops [research,power,transport]={:?}",
            self.queued_research,
            self.completed_research,
            self.strategic_powers,
            self.transports,
            [self.researched(), self.used_power(), self.transported()]
        );
    }

    pub(super) fn researched(&self) -> bool {
        self.completed_research
            .keys()
            .any(|name| self.queued_research.contains_key(name))
    }

    pub(super) fn used_power(&self) -> bool {
        !self.strategic_powers.is_empty()
    }
    pub(super) fn transported(&self) -> bool {
        !self.transports.is_empty()
    }
}

pub fn require_supported(game: &Skirmish) -> Result<(), Box<dyn Error>> {
    let unsupported = game.opponent_unsupported();
    if unsupported.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Original AI dispatched unsupported calls at frame {}: {}",
            game.tick,
            unsupported.join(", ")
        )
        .into())
    }
}
