use crate::{
    playtest::Match,
    skirmish_verification::{advance_until, construct, friendly_entity, produce_type, require},
    strategy_verification::template,
};
use generals_sim::skirmish::{Faction, Kind, PlayerSlot, Skirmish};
use std::error::Error;

pub(super) struct Scene {
    pub(super) driver: usize,
    pub(super) car: usize,
    pub(super) victim: usize,
    pub(super) escort: usize,
}

pub(super) fn prepare(battle: &mut Match) -> Result<Scene, Box<dyn Error>> {
    battle.start_slots(
        (0..battle.simulation.slots.len())
            .map(|owner| PlayerSlot {
                faction: (owner < 2).then_some(Faction::Gla),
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
                        && (owner >= 2 || battle.simulation.players[owner].faction == Faction::Gla)
                }),
        "native scenario did not start its two chosen factions with remaining map slots closed",
    )?;
    let game = &mut battle.simulation;
    let car = game
        .entities
        .iter()
        .position(|actor| actor.alive() && game.catalog[actor.type_index].name == "TruckWork")
        .ok_or("original Whiteout TruckWork missing")?;
    let builder = friendly_entity(game, Kind::Builder, 0)?;
    let barracks = construct(game, builder, Kind::Barracks, 0)?;
    let driver = produce_type(game, barracks, template(game, "GLAInfantryTerrorist")?, 0)?;
    let worker = template(game, "GLAInfantryWorker")?;
    let center = friendly_entity(game, Kind::CommandCenter, 0)?;
    let escort = produce_type(game, center, worker, 0)?;
    let center = friendly_entity(game, Kind::CommandCenter, 1)?;
    let victim = produce_type(game, center, worker, 1)?;
    let position = game.entities[car].position;
    // A sight escort is not entering the car. Its ordinary move destination
    // must stay outside the occupied truck footprint, opposite the blast victim.
    approach(game, escort, [position[0] - 110.0, position[1]])?;
    approach(game, victim, [position[0] + 110.0, position[1]])?;
    game.move_to(driver, game.entities[car].position)?;
    advance_until(
        game,
        18_000,
        "paid Terrorist scouting original civilian car",
        |game| {
            let driver_position = game.entities[driver].position;
            let car_position = game.entities[car].position;
            game.can_make_car_bomb(driver, car)
                && (driver_position[0] - car_position[0])
                    .hypot(driver_position[1] - car_position[1])
                    < 40.0
        },
    )?;
    game.stop(driver)?;
    require(
        !game.entities[car].car_bomb(),
        "car converted before normal enter command",
    )?;
    battle.select_objects(&[driver], true);
    Ok(Scene {
        driver,
        car,
        victim,
        escort,
    })
}

fn approach(game: &mut Skirmish, actor: usize, goal: [f32; 2]) -> Result<(), Box<dyn Error>> {
    game.move_to(actor, goal)?;
    if let Err(error) = advance_until(
        game,
        18_000,
        "paid Worker reaching original Whiteout truck",
        |game| {
            let position = game.entities[actor].position;
            (position[0] - goal[0]).hypot(position[1] - goal[1]) < 15.0
        },
    ) {
        return Err(format!(
            "{error}; worker={actor} owner={} goal={goal:?} current={:?}; {}",
            game.entities[actor].owner,
            game.object_position(actor),
            generals_sim::skirmish::diagnostics::movement_details(game, actor)
        )
        .into());
    }
    game.stop(actor)?;
    Ok(())
}
