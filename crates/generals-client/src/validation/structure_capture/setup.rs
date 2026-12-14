#[cfg(local_validation)]
use crate::validation::skirmish_verification::advance_until;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::construct;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::friendly_entity;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::produce;
#[cfg(local_validation)]
use crate::validation::skirmish_verification::require;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
#[cfg(local_validation)]
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use std::error::Error;

pub(super) struct Setup {
    pub topple: bool,
    pub target: usize,
    pub tanks: Vec<usize>,
    pub position: [f32; 3],
    pub height: f32,
}

#[cfg(local_validation)]
fn structure_target(game: &Skirmish, name: &str, home: [f32; 2]) -> Result<usize, Box<dyn Error>> {
    game.entities
        .iter()
        .enumerate()
        .filter(|(_, actor)| {
            game.players[actor.owner].faction == Faction::Civilian
                && game.catalog[actor.type_index].name == name
        })
        .min_by(|(_, left), (_, right)| {
            let distance =
                |position: [f32; 2]| (position[0] - home[0]).hypot(position[1] - home[1]);
            distance(left.position).total_cmp(&distance(right.position))
        })
        .map(|(id, _)| id)
        .ok_or_else(|| "original map lacks required civilian structure".into())
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/structure_capture/setup/installed.rs"
));

#[cfg(test)]
#[cfg(local_validation)]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/structure_capture/setup/tests.rs"
    ));
}
