// Paid original Angry Mob, its six authored child types, and Arm the Mob.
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
use std::error::Error;
#[cfg(local_validation)]
use std::path::Path;

#[cfg(local_validation)]
pub struct Setup {
    pub nexus: usize,
    pub palace: usize,
    pub target: usize,
}

#[cfg(local_validation)]
pub fn verify_children(game: &Skirmish, nexus: usize) -> Result<(), Box<dyn Error>> {
    let children = game.spawned_children(nexus);
    require(children.len() == 10, "original Mob has ten members")?;
    let sequence = [
        "GLAInfantryAngryMobPistol01",
        "GLAInfantryAngryMobRock02",
        "GLAInfantryAngryMobMolotov02",
        "GLAInfantryAngryMobPistol03",
        "GLAInfantryAngryMobRock04",
        "GLAInfantryAngryMobMolotov02",
        "GLAInfantryAngryMobPistol05",
    ];
    for (index, &child) in children.iter().enumerate() {
        let actor = &game.entities[child];
        require(
            actor.alive()
                && actor.spawn_master() == Some(nexus)
                && !actor.disabled_held()
                && game.catalog[actor.type_index].name == sequence[index % sequence.len()],
            "Mob lost an authored child type, spawn order, master or normal ground movement",
        )?;
    }
    Ok(())
}

#[cfg(local_validation)]
pub fn weapon_names(game: &Skirmish, nexus: usize) -> Vec<String> {
    game.presentation
        .shots
        .iter()
        .filter(|shot| game.entities[shot.source].spawn_master() == Some(nexus))
        .filter_map(|shot| {
            game.catalog[game.entities[shot.source].type_index].weapon_template(shot.weapon_index)
        })
        .map(|weapon| weapon.name.clone())
        .collect()
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/angry_mob_verification.rs"
));
