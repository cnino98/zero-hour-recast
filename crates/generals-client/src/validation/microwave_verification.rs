// Paid original Microwave tank disable, garrison-clear and emitter consumers.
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
use crate::validation::skirmish_verification::require;
use crate::validation::strategy_verification::template;
use generals_sim::skirmish::DamageType;
#[cfg(local_validation)]
use generals_sim::skirmish::Faction;
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
use generals_sim::skirmish::Skirmish;
use std::error::Error;

pub struct Setup {
    pub tank: usize,
    pub target: usize,
    pub garrison: usize,
    pub riders: Vec<usize>,
    pub barracks: usize,
}

// These are original-data capture prerequisites, not generic catalog admission.
#[cfg(local_validation)]
pub fn original_emitter_index(
    unit: &generals_sim::skirmish::UnitType,
    expected: &str,
) -> Result<usize, Box<dyn Error>> {
    let [module] = unit.behavior.fire_weapons.as_slice() else {
        return Err("original capture requires its sole authored FireWeaponUpdate".into());
    };
    if module
        .weapon
        .as_ref()
        .is_none_or(|weapon| weapon.name != expected)
    {
        return Err("original capture requires its authored emitter Weapon".into());
    }
    unit.fire_weapon_index(0)
        .ok_or_else(|| "original capture emitter binding missing".into())
}

pub struct EmitterProduction {
    first_new: usize,
    producer: usize,
    type_index: usize,
}

pub fn queue_emitter(
    game: &mut Skirmish,
    setup: &Setup,
) -> Result<EmitterProduction, Box<dyn Error>> {
    game.stop(setup.tank)?;
    let type_index = template(game, "ChinaInfantryRedguard")?;
    let first_new = game.entities.len();
    let owner = game.entities[setup.barracks].owner;
    let cash = game.players[owner].cash;
    game.train(setup.barracks, type_index)?;
    require(
        cash.checked_sub(game.catalog[type_index].cost) == Some(game.players[owner].cash),
        "emitter infantry production did not deduct installed BuildCost",
    )?;
    Ok(EmitterProduction {
        first_new,
        producer: setup.barracks,
        type_index,
    })
}

pub fn emitter_ready(game: &Skirmish, production: &EmitterProduction) -> Option<usize> {
    game.entities[production.first_new..]
        .iter()
        .position(|actor| {
            actor.producer() == Some(production.producer)
                && actor.type_index == production.type_index
                && actor.complete()
                && !matches!(actor.ai.order, generals_sim::skirmish::Order::Exit(_))
        })
        .map(|index| production.first_new + index)
}

pub struct Emission {
    pub victim: usize,
    health: f32,
    damage: f32,
    last_actual: u64,
    pub damage_frame: Option<(u64, u8)>,
}

pub fn observe_emitter(
    game: &Skirmish,
    setup: &Setup,
    emission: &mut Emission,
) -> Result<(), Box<dyn Error>> {
    let index = game.catalog[game.entities[setup.tank].type_index]
        .fire_weapon_index(0)
        .ok_or("missing indexed emitter")?;
    let shot = game
        .presentation
        .shots
        .iter()
        .find(|shot| shot.source == setup.tank && shot.weapon_index == index);
    if shot.is_some() {
        require(
            game.tick >= emission.last_actual + 30,
            "emitter fired during actual-weapon exclusion",
        )?;
    }
    let health = game.entities[emission.victim].health;
    if health.to_bits() != emission.health.to_bits() {
        let shot = shot.ok_or_else(|| {
            let victim = &game.entities[emission.victim];
            let attacker = victim.last_attacker().map(|id| {
                let actor = &game.entities[id];
                (id, game.catalog[actor.type_index].name.as_str(), actor.owner)
            });
            let tank_shots = game.presentation.shots.iter()
                .filter(|shot| shot.source == setup.tank)
                .map(|shot| (shot.weapon_index, shot.weapon_slot, shot.target, shot.veterancy))
                .collect::<Vec<_>>();
            let victim_shots = game.presentation.shots.iter()
                .filter(|shot| shot.target == Some(emission.victim))
                .map(|shot| (shot.source, shot.weapon_index, shot.weapon_slot))
                .collect::<Vec<_>>();
            format!(
                "paid emitter victim damaged without actual emitter shot: tick={} victim={} health_previous={} health_current={} expected_damage={} position={:?} veterancy={} death={} last_attacker={attacker:?} emitter_index={index} tank_shots={tank_shots:?} victim_shots={victim_shots:?}",
                game.tick, emission.victim, emission.health, health, emission.damage,
                victim.position, victim.veterancy, victim.death_type() as u8,
            )
        })?;
        require(
            health.to_bits() == (emission.health - emission.damage).to_bits(),
            "paid emitter damage differs from original weapon and infantry armor",
        )?;
        emission.damage_frame = Some((game.tick, shot.veterancy));
    }
    emission.health = health;
    Ok(())
}

pub fn prepare_emitter(
    game: &mut Skirmish,
    setup: &Setup,
    victim: usize,
    last_actual: u64,
) -> Result<Emission, Box<dyn Error>> {
    game.stop(setup.tank)?;
    let victim_id = victim;
    let victim = &game.entities[victim_id];
    if !victim.alive() || victim.veterancy != 0 {
        let attacker = victim.last_attacker().map(|id| {
            let actor = &game.entities[id];
            (
                id,
                game.catalog[actor.type_index].name.as_str(),
                actor.owner,
            )
        });
        return Err(format!(
            "paid emitter victim must be a live ordinary infantry: tick={} id={} template={} owner={} health={} veterancy={} position={:?} idle={} death={} last_attacker={attacker:?}",
            game.tick, victim_id, game.catalog[victim.type_index].name,
            victim.owner, victim.health, victim.veterancy, victim.position,
            matches!(victim.ai.order, generals_sim::skirmish::Order::Idle), victim.death_type() as u8,
        ).into());
    }
    let unit = &game.catalog[game.entities[setup.tank].type_index];
    let weapon = unit
        .weapon_template(unit.fire_weapon_index(0).ok_or("missing indexed emitter")?)
        .ok_or("missing emitter weapon")?;
    let damage =
        weapon.damage * game.catalog[victim.type_index].armor[DamageType::Microwave as usize];
    require(
        damage > 0.0,
        "paid emitter victim has no Microwave damage response",
    )?;
    let emission = Emission {
        victim: victim_id,
        health: victim.health,
        damage,
        last_actual,
        damage_frame: None,
    };
    let tank_start = game.entities[setup.tank].position;
    let victim_start = game.entities[victim_id].position;
    // Move into the emitter radius without driving through the infantry.
    // The original tank would otherwise crush the target during the capture.
    let delta = [
        victim_start[0] - tank_start[0],
        victim_start[1] - tank_start[1],
    ];
    let distance = delta[0].hypot(delta[1]);
    let separation = weapon.range * 0.65;
    if distance > separation {
        let fraction = 0.5 * (1.0 - separation / distance);
        let offset = delta.map(|axis| axis * fraction);
        game.move_to(
            victim_id,
            [victim_start[0] - offset[0], victim_start[1] - offset[1]],
        )?;
        game.move_to(
            setup.tank,
            [tank_start[0] + offset[0], tank_start[1] + offset[1]],
        )?;
    }
    Ok(emission)
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/microwave_verification.rs"
));
