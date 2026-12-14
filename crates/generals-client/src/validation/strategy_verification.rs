// Paid installed Strategy Center and army-research command paths.
#[cfg(local_validation)]
use crate::validation::skirmish_verification::advance_until;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::construct;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::construct_type;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::friendly_entity;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::produce_type;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::require;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::FlightRules;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
#[cfg(local_validation)]
use generals_sim::skirmish::ProjectileFxStage;
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use generals_sim::skirmish::WeaponFxEvent;
#[cfg(local_validation)]
use generals_sim::skirmish::battle_plan::Plan;
use std::error::Error;

#[cfg(local_validation)]
pub struct Setup {
    pub center: usize,
    pub tank: usize,
    pub factory: usize,
}

pub fn template(game: &Skirmish, name: &str) -> Result<usize, Box<dyn Error>> {
    game.catalog
        .iter()
        .position(|unit| unit.name == name)
        .ok_or_else(|| format!("missing original {name}").into())
}

#[cfg(local_validation)]
pub fn research(game: &mut Skirmish, producer: usize, name: &str) -> Result<(), Box<dyn Error>> {
    let owner = game.entities[producer].owner;
    let index = game.catalog[game.entities[producer].type_index]
        .maintenance
        .research
        .iter()
        .position(|upgrade| upgrade.name == name)
        .ok_or_else(|| format!("missing original research {name}"))?;
    let upgrade = &game.catalog[game.entities[producer].type_index]
        .maintenance
        .research[index];
    let cost = upgrade.cost;
    let player_upgrade = upgrade.player;
    advance_until(game, 18_000, "ordinary supplies funding research", |game| {
        game.players[owner].cash >= cost
    })?;
    let before = game.players[owner].cash;
    game.queue_upgrade(producer, index)?;
    require(
        game.players[owner].cash == before - cost,
        "research did not charge original cost",
    )?;
    advance_until(game, 9_000, "paid original research completion", |game| {
        if player_upgrade {
            game.has_upgrade(owner, name)
        } else {
            game.object_has_upgrade(producer, name)
        }
    })
}

#[cfg(local_validation)]
pub fn activate(game: &mut Skirmish, center: usize, plan: Plan) -> Result<(), Box<dyn Error>> {
    require(
        game.choose_battle_plan(center, plan),
        "original battle-plan command rejected",
    )?;
    advance_until(game, 1500, "source battle-plan transition", |game| {
        game.entities[center].battle_plan() == Some(plan)
    })
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/strategy_verification.rs"
));
