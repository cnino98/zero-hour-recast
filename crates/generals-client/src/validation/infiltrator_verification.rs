// Paid original Black Lotus and Scout Drone source-command acceptance.
#[cfg(local_validation)]
use crate::content::world_data;
#[cfg(local_validation)]
use crate::playtest::MAP_NAME;
#[cfg(local_validation)]
use crate::skirmish_data;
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
use crate::world::terrain::Terrain;
#[cfg(local_validation)]
use generals_assets::map::MapData;
#[cfg(local_validation)]
use generals_assets::virtual_assets::VirtualAssets;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
#[cfg(local_validation)]
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use generals_sim::skirmish::special_ability::FeedbackEffect;
#[cfg(local_validation)]
use std::error::Error;
#[cfg(local_validation)]
use std::path::Path;

pub struct Setup {
    pub actor: usize,
    pub cash: usize,
    pub vehicle: usize,
    pub building: usize,
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/infiltrator_verification.rs"
));
