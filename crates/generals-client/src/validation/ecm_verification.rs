// Paid ECM vehicle disable and missile deflection through ordinary commands.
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
use crate::validation::strategy_verification::template;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
use generals_sim::skirmish::Skirmish;
use std::error::Error;

pub struct Setup {
    pub tank: usize,
    pub vehicle: usize,
    pub launcher: usize,
}

pub fn start_jammer(game: &mut Skirmish, setup: &Setup) -> Result<(), Box<dyn Error>> {
    game.stop(setup.tank)?;
    game.attack(setup.launcher, setup.tank)?;
    Ok(())
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/ecm_verification.rs"
));
