//! Read-only observations of the original China Hacker and garrison recipes.
use super::Skirmish;
use generals_sim::skirmish::income::Effect;
use std::error::Error;

pub(super) struct Income {
    center: Option<u64>,
    hacker: Option<u64>,
    outdoor: u64,
    pub(super) received_inside: bool,
}

impl Income {
    pub(super) const fn new() -> Self {
        Self {
            center: None,
            hacker: None,
            outdoor: 0,
            received_inside: false,
        }
    }

    pub(super) fn observe(&mut self, game: &Skirmish) -> Result<(), Box<dyn Error>> {
        for actor in &game.entities {
            if actor.owner != 1 || !actor.complete() {
                continue;
            }
            let unit = &game.catalog[actor.type_index];
            if unit.name == "ChinaInternetCenter" && self.center.is_none() {
                self.center = Some(game.tick);
                println!(
                    "Original China AI completed Internet Center at {}",
                    game.tick
                );
            }
            if unit.behavior.hacking.is_some() && self.hacker.is_none() {
                self.hacker = Some(game.tick);
                println!("Original China AI produced Hacker at {}", game.tick);
            }
        }
        for event in &game.presentation.hacking_events {
            let actor = &game.entities[event.object];
            if actor.owner != 1 {
                continue;
            }
            let Effect::Cash { amount, .. } = event.effect else {
                continue;
            };
            if let Some(host) = actor.contained_by() {
                let container = &game.entities[host];
                if container.owner != actor.owner
                    || game.catalog[container.type_index].name != "ChinaInternetCenter"
                    || amount == 0
                {
                    return Err("AI Hacker deposited income inside an unexpected host".into());
                }
                if !self.received_inside {
                    println!(
                        "Original China AI Center/Hacker chain passed at {}: center {:?}, Hacker {:?}, object {} inside own center {host}, contained deposit ${amount}, prior outdoor income ${}",
                        game.tick, self.center, self.hacker, event.object, self.outdoor
                    );
                    self.received_inside = true;
                }
            } else {
                self.outdoor += u64::from(amount);
            }
        }
        Ok(())
    }

    pub(super) fn report(&self, game: &Skirmish) {
        println!(
            "Original China AI income at frame {} / outcome {:?}: center {:?}, Hacker {:?}, outdoor income ${}, positive own contained payment {}. No recipe conditions or AI state were changed.",
            game.tick, game.outcome, self.center, self.hacker, self.outdoor, self.received_inside
        );
    }
}

pub(super) fn observe_garrisons(game: &Skirmish, observed: &mut Vec<usize>) {
    for (host, actor) in game.entities.iter().enumerate() {
        let unit = &game.catalog[actor.type_index];
        if actor.owner == 0
            || !actor.complete()
            || !matches!(unit.name.as_str(), "ChinaBunker" | "GLAPalace")
            || game.passengers(host).is_empty()
            || observed.contains(&host)
        {
            continue;
        }
        let passengers = game
            .passengers(host)
            .iter()
            .map(|&id| {
                let passenger = &game.entities[id];
                (
                    id,
                    &game.catalog[passenger.type_index].name,
                    passenger.owner,
                )
            })
            .collect::<Vec<_>>();
        println!(
            "Original AI {} occupied {} {host} at {}: passengers {passengers:?}",
            actor.owner, unit.name, game.tick
        );
        observed.push(host);
    }
}

pub(super) fn report_recipes(game: &Skirmish) {
    for (owner, player) in game.players.iter().enumerate().skip(1) {
        let stats = &player.statistics;
        println!(
            "AI recipe diagnostics owner {owner}: active {}, cash {}, earned {}, spent {}, units built {}, units lost {}, buildings built {}",
            game.player_active(owner),
            player.cash,
            stats.money_earned,
            stats.money_spent,
            stats.units_built,
            stats.units_lost,
            stats.buildings_built
        );
    }
    for (id, actor) in game.entities.iter().enumerate() {
        let unit = &game.catalog[actor.type_index];
        let hacker = unit.behavior.hacking.is_some();
        let host = matches!(
            unit.name.as_str(),
            "ChinaInternetCenter"
                | "ChinaPropagandaCenter"
                | "ChinaGattlingCannon"
                | "ChinaBunker"
                | "GLAPalace"
        );
        let infantry = actor.alive()
            && matches!(
                unit.name.as_str(),
                "ChinaInfantryTankHunter" | "GLAInfantryTunnelDefender"
            );
        if actor.owner == 0 || !(hacker || host || infantry) {
            continue;
        }
        println!(
            "AI recipe object {id} {} owner {}: exists {}, alive {}, complete {}, contained {:?}, passengers {:?}, hacking {:?}, repair target {:?}; {}",
            unit.name,
            actor.owner,
            actor.exists(),
            actor.alive(),
            actor.complete(),
            actor.contained_by(),
            game.passengers(id),
            actor.hacking_condition(),
            actor.repair_task_target(),
            generals_sim::skirmish::diagnostics::movement_details(game, id)
        );
        if hacker && actor.alive() {
            for (center, target) in game.entities.iter().enumerate().filter(|(_, target)| {
                target.alive() && game.catalog[target.type_index].name == "ChinaInternetCenter"
            }) {
                println!(
                    "  Hacker {id} -> center {center}, owner {}, can enter {}, center distance {}",
                    target.owner,
                    game.can_enter(id, center),
                    (actor.position[0] - target.position[0])
                        .hypot(actor.position[1] - target.position[1])
                );
            }
        }
    }
}
