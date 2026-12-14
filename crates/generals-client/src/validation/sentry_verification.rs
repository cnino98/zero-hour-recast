// Paid original Sentry Drone production, research, concealment and deployment.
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
use crate::validation::strategy_verification::research;
#[cfg(local_validation)]
use crate::validation::strategy_verification::template;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use std::error::Error;

pub struct Setup {
    pub drone: usize,
    pub factory: usize,
    pub target: usize,
}

impl Setup {
    pub fn approach_drone(&self, game: &mut Skirmish) -> Result<[f32; 2], &'static str> {
        let point = game.entities[self.drone].position;
        // Use the open ground the drone just crossed, clear of the ridge
        // beyond its stopping point. Keep the dozer moving until it arrives.
        let approach = [point[0] - 85.0, point[1]];
        game.stop(self.drone)?;
        game.move_to(self.target, approach)?;
        Ok(approach)
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/sentry_verification.rs"
));
