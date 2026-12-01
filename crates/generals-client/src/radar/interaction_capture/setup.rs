use crate::{
    playtest::Match,
    skirmish_verification::{advance_until, construct, friendly_entity, produce_type, require},
    strategy_verification::template,
};
use bevy::prelude::Vec2;
use generals_sim::skirmish::{Faction, Kind, PlayerSlot};
use std::error::Error;

pub(super) struct Scene {
    pub(super) attacker: usize,
    pub(super) structure: usize,
    pub(super) center: usize,
    pub(super) target: usize,
    pub(super) retreat: [f32; 2],
    pub(super) health: f32,
    pub(super) ping: usize,
}

pub(super) fn prepare(battle: &mut Match) -> Result<Scene, Box<dyn Error>> {
    battle.start_slots(
        (0..battle.simulation.slots.len())
            .map(|owner| PlayerSlot {
                faction: (owner < 2).then_some(Faction::Usa),
                occupied: owner < 2,
                difficulty: None,
                team: None,
                start: (owner < 2).then_some(owner),
                color: (owner < 2).then_some(owner),
            })
            .collect(),
    );
    require(
        battle.started
            && battle
                .simulation
                .slots
                .iter()
                .enumerate()
                .all(|(owner, slot)| {
                    slot.occupied == (owner < 2)
                        && (owner >= 2 || battle.simulation.players[owner].faction == Faction::Usa)
                }),
        "native scenario did not start its two chosen factions with remaining map slots closed",
    )?;
    let game = &mut battle.simulation;
    let builder = friendly_entity(game, Kind::Builder, 0)?;
    let structure = construct(game, builder, Kind::PowerPlant, 0)?;
    let builder = friendly_entity(game, Kind::Builder, 1)?;
    construct(game, builder, Kind::PowerPlant, 1)?;
    let barracks = construct(game, builder, Kind::Barracks, 1)?;
    let ranger = template(game, "AmericaInfantryRanger")?;
    let attacker = produce_type(game, barracks, ranger, 1)?;
    let position = Vec2::from_array(game.entities[structure].position);
    let direction = (Vec2::from_array(game.entities[attacker].position) - position).normalize();
    let retreat = (position + direction * 230.0).to_array();
    game.move_to(attacker, retreat)?;
    advance_until(
        game,
        18_000,
        "paid Ranger reaching radar warning scene",
        |game| {
            Vec2::from_array(game.entities[attacker].position)
                .distance_squared(Vec2::from_array(retreat))
                < 20.0_f32.powi(2)
        },
    )?;
    game.stop(attacker)?;
    let center = friendly_entity(game, Kind::CommandCenter, 0)?;
    let target = friendly_entity(game, Kind::CommandCenter, 1)?;
    require(game.has_radar(0), "original USA command center lacks radar")?;
    require(
        !game.visible_to(0, target),
        "radar power target already revealed",
    )?;
    require(
        game.can_use_power(center, super::POWER),
        "original satellite not ready",
    )?;
    Ok(Scene {
        attacker,
        structure,
        center,
        target,
        retreat,
        health: game.entities[structure].health,
        ping: template(game, "SpySatellitePing")?,
    })
}
