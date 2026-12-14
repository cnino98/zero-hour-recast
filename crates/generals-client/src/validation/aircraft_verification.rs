// Paid USA airfield and aircraft orders on the original Fallen Empire map.
#[cfg(local_validation)]
pub mod comanche_trial;

#[cfg(local_validation)]
pub mod crash {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/aircraft_verification/crash.rs"
    ));
}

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
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use std::error::Error;
#[cfg(local_validation)]
use std::path::Path;

pub struct Setup {
    pub airfield: usize,
    pub raptor: usize,
    pub comanche: usize,
    pub target: usize,
}

#[cfg(local_validation)]
pub fn research_rocket_pods(game: &mut Skirmish, setup: &Setup) -> Result<(), Box<dyn Error>> {
    require(
        !game.location_weapon_ready(setup.comanche, 2),
        "Rocket pods available before research",
    )?;
    game.stop(setup.comanche)?;
    crate::validation::strategy_verification::research(
        game,
        setup.airfield,
        "Upgrade_ComancheRocketPods",
    )?;
    require(
        game.location_weapon_ready(setup.comanche, 2),
        "Paid rocket-pod research did not allocate TERTIARY",
    )?;
    Ok(())
}

#[cfg(local_validation)]
pub fn approach(game: &mut Skirmish, actor: usize, target: usize) -> Result<(), Box<dyn Error>> {
    let point = game.entities[target].position;
    let goal = [point[0] + 100.0, point[1] - 160.0];
    game.move_to(actor, goal)?;
    advance_until(
        game,
        5400,
        "aircraft ordinary takeoff and approach",
        |game| {
            let aircraft = &game.entities[actor];
            aircraft.aircraft_phase() == Some("idle")
                && game.height_above_ground(actor)
                    > game.catalog[aircraft.type_index]
                        .locomotor
                        .airborne_targeting_height
                && (aircraft.position[0] - goal[0]).hypot(aircraft.position[1] - goal[1]) < 120.0
                && game.logically_visible(0, target)
        },
    )
    .map_err(|error| format!("{error}; {}", details(game, actor)).into())
}

pub fn details(game: &Skirmish, id: usize) -> String {
    let actor = &game.entities[id];
    format!(
        "aircraft={id} tick={} phase={:?} position={:?} height={:?} health={} ammo={} moving={}",
        game.tick,
        actor.aircraft_phase(),
        actor.position,
        actor.flight_height(),
        actor.health,
        actor.weapon_rounds_remaining(0),
        actor.moving()
    )
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/aircraft_verification.rs"
));
