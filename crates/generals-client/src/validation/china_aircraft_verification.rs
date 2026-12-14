// Paid China hangars, `MiG` sorties and the original shared eight-impact firestorm.
#[cfg(local_validation)]
pub mod crash;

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
use generals_sim::skirmish::Skirmish;
#[cfg(local_validation)]
use std::error::Error;
#[cfg(local_validation)]
use std::path::Path;

pub struct Setup {
    pub airfield: usize,
    pub migs: [usize; 4],
    pub target: usize,
    pub assembly: [f32; 2],
}

#[cfg(local_validation)]
pub fn upgrade(game: &mut Skirmish, setup: &Setup) -> Result<(), Box<dyn Error>> {
    require(
        setup
            .migs
            .iter()
            .all(|&id| game.entities[id].max_health.to_bits() == 160.0_f32.to_bits()),
        "unresearched MiG did not use original 160 health",
    )?;
    research(game, setup.airfield, "Upgrade_ChinaAircraftArmor")?;
    require(
        setup.migs.iter().all(|&id| {
            game.entities[id].max_health.to_bits() == 200.0_f32.to_bits()
                && game.entities[id].health.to_bits() == 200.0_f32.to_bits()
        }),
        "Aircraft Armor did not add 40 maximum and current health to parked MiGs",
    )?;
    let builder = friendly_entity(game, Kind::Builder, 0)?;
    let factory_type = template(game, "ChinaWarFactory")?;
    let cost = game.catalog[factory_type].cost;
    advance_until(
        game,
        18000,
        "ordinary supply income funding China War Factory",
        |game| game.players[0].cash >= cost,
    )?;
    let factory = construct_type(game, builder, factory_type, 0)?;
    research(game, factory, "Upgrade_ChinaBlackNapalm")?;
    require(
        setup.migs.iter().all(|&id| {
            let actor = &game.entities[id];
            actor.active_weapon(&game.catalog[actor.type_index]).name == "BlackNapalmMissileWeapon"
        }),
        "Black Napalm did not replace every existing MiG primary weapon",
    )
}

#[cfg(local_validation)]
pub fn approach(game: &mut Skirmish, setup: &Setup) -> Result<(), Box<dyn Error>> {
    scout(game, setup)?;
    for (&id, offset) in setup.migs.iter().zip([-45.0, -15.0, 15.0, 45.0]) {
        game.move_to(id, [setup.assembly[0] + offset, setup.assembly[1]])?;
    }
    let mut ready = [false; 4];
    for _ in 0..7200 {
        game.step();
        for (index, &id) in setup.migs.iter().enumerate() {
            let actor = &game.entities[id];
            ready[index] = actor.aircraft_phase() == Some("idle")
                && game.height_above_ground(id) > 10.0
                && (actor.position[0] - setup.assembly[0])
                    .hypot(actor.position[1] - setup.assembly[1])
                    < 200.0;
        }
        if ready.into_iter().all(|value| value) && game.logically_visible(0, setup.target) {
            require(
                setup
                    .migs
                    .iter()
                    .all(|&id| game.entities[id].weapon_rounds_remaining(0) == 2),
                "MiG staging consumed missiles before the ordered volley",
            )?;
            return Ok(());
        }
    }
    Err(format!("MiG formation approach timed out: {}", details(game, setup)).into())
}

#[cfg(local_validation)]
pub fn scout(game: &mut Skirmish, setup: &Setup) -> Result<(), Box<dyn Error>> {
    let builder = friendly_entity(game, Kind::Builder, 0)?;
    let target = game.entities[setup.target].position;
    game.move_to(builder, [target[0], target[1] - 190.0])?;
    advance_until(game, 7200, "real dozer scouting the MiG target", |game| {
        game.logically_visible(0, setup.target)
    })
}

pub fn details(game: &Skirmish, setup: &Setup) -> String {
    setup
        .migs
        .iter()
        .map(|&id| crate::validation::aircraft_verification::details(game, id))
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/china_aircraft_verification.rs"
));
