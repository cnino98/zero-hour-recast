//! Original Whiteout civilian conversion, contact suicide and physical car debris.
use crate::{
    capture_framing,
    input::{self, Mouse},
    playtest::{CameraRig, Match},
    playtest_view::Capture,
    skirmish_verification::require,
    terrain::Terrain,
};
use bevy::prelude::*;
use generals_sim::skirmish::DeathType;
use std::error::Error;

mod setup;
mod view;

#[derive(Resource)]
struct Check {
    scene: setup::Scene,
    phase: Phase,
    began: Option<f64>,
    attack: u64,
    deaths: [u32; 3],
    points: u32,
    death: Option<u64>,
    debris_start: usize,
    sound: bool,
    fire_sound: bool,
    sample: Option<(u64, usize, [f32; 3])>,
}

#[derive(Debug)]
enum Phase {
    Before,
    Enter,
    Converting,
    Armed,
    Attack,
    Second,
    Done,
}

pub fn prepare(app: &mut App, battle: &mut Match) -> Result<(), Box<dyn Error>> {
    let scene = setup::prepare(battle)?;
    app.insert_resource(Check {
        scene,
        phase: Phase::Before,
        began: None,
        attack: 0,
        deaths: [0; 3],
        points: 0,
        death: None,
        debris_start: 0,
        sound: false,
        fire_sound: false,
        sample: None,
    });
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    Ok(())
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        frame
            .after(crate::playtest::camera_controls)
            .before(crate::playtest::update_camera),
    );
    app.add_systems(
        PostUpdate,
        inspect
            .after(bevy::ui::UiSystems::Layout)
            .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
}

fn inspect(
    mut check: ResMut<Check>,
    view: view::View,
    mut battle: ResMut<Match>,
    mut mouse: ResMut<Mouse>,
    mut time: ResMut<Time<Virtual>>,
    mut capture: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
) {
    if matches!(check.phase, Phase::Done) {
        return;
    }
    let now = view.clock.elapsed_secs_f64();
    let began = *check.began.get_or_insert(now);
    let result = (|| {
        if now - began >= 90.0 {
            let car_position = battle.simulation.object_position(check.scene.car);
            let target = match check.phase {
                Phase::Before | Phase::Enter | Phase::Converting => check.scene.driver,
                _ => check.scene.victim,
            };
            let target_position = battle.simulation.object_position(target);
            return Err(format!(
                "Whiteout car bomb native capture timed out phase={:?} frame={} car={car_position:?} target={target} target_position={target_position:?}",
                check.phase, battle.simulation.tick
            )
            .into());
        }
        if !capture.ready_for_scenario() {
            return Ok(());
        }
        let car = check.scene.car;
        match check.phase {
            Phase::Before => {
                if view.frame.visible(&battle, car)?
                    && view.frame.visible(&battle, check.scene.driver)?
                {
                    capture.intermediate("p04-car-bomb-civilian.png");
                    check.phase = Phase::Enter;
                }
            }
            Phase::Enter => {
                require(
                    input::car_bomb::issue(&mut battle, &mut mouse, car, true),
                    "ordinary context enter command rejected original civilian",
                )?;
                check.phase = Phase::Converting;
                time.unpause();
            }
            Phase::Converting => {
                if battle.simulation.entities[car].car_bomb() {
                    verify_conversion(&battle, &check)?;
                    battle.select_objects(&[car], true);
                    check.phase = Phase::Armed;
                    time.pause();
                }
            }
            Phase::Armed => {
                if !view.frame.visible(&battle, car)? || !view.controls(&battle)? {
                    return Ok(());
                }
                capture.intermediate("p04-car-bomb-converted.png");
                let game = &mut battle.simulation;
                check.deaths = [
                    game.players[0].statistics.units_lost,
                    game.players[1].statistics.units_lost,
                    game.players[0].statistics.units_destroyed,
                ];
                check.points = game.players[0].skill_points;
                check.debris_start = game.entities.len();
                check.attack = game.tick;
                game.attack(car, check.scene.victim)?;
                check.phase = Phase::Attack;
            }
            Phase::Attack => inspect_attack(&mut check, view, &battle, &mut time, &mut capture)?,
            Phase::Second => {
                time.unpause();
                let (tick, hull, position) = check.sample.ok_or("car debris sample missing")?;
                if battle.simulation.tick < tick + 2 {
                    return Ok(());
                }
                require(
                    battle.simulation.object_position(hull).map(f32::to_bits)
                        != position.map(f32::to_bits),
                    "original burned car hull did not move between rendered timestamps",
                )?;
                if view.explosion(&battle, &check)? == Some(hull) {
                    time.pause();
                    check.phase = Phase::Done;
                    capture.finish_scenario();
                    println!(
                        "Original Whiteout TruckWork: paid Terrorist/context conversion, civilian and converted meshes/controls, paid Worker contact kill, SUICIDED/source accounting, original explosion/CarDie audio and moving CVCarHulk plus CVGeneric debris rendered; CarBomberDie callback preserved, played={}, all declared original samples absent={}",
                        check.fire_sound,
                        view.source_audio.car_bomb_fire_sound_missing()
                    );
                }
            }
            Phase::Done => {}
        }
        Ok::<(), Box<dyn Error>>(())
    })();
    if let Err(error) = result {
        error!("Whiteout car bomb native acceptance: {error}");
        check.phase = Phase::Done;
        exit.write(AppExit::error());
    }
}

fn frame(
    check: Res<Check>,
    battle: Res<Match>,
    terrain: Res<Terrain>,
    mut camera: ResMut<CameraRig>,
) {
    let check = check.into_inner();
    let battle = battle.into_inner();
    let terrain = terrain.into_inner();
    let target = match check.phase {
        Phase::Before | Phase::Enter | Phase::Converting => check.scene.driver,
        _ => check.scene.victim,
    };
    let car = battle.simulation.object_position(check.scene.car);
    let target = battle.simulation.object_position(target);
    let focus = std::array::from_fn(|axis| (car[axis] + target[axis]) * 0.5);
    camera.distance = camera.settings.min_height;
    capture_framing::focus_on(&mut camera, terrain, focus);
}

fn inspect_attack(
    check: &mut Check,
    view: view::View,
    battle: &Match,
    time: &mut Time<Virtual>,
    capture: &mut Capture,
) -> Result<(), Box<dyn Error>> {
    time.unpause();
    let game = &battle.simulation;
    let car = check.scene.car;
    require(
        game.tick - check.attack < 3000,
        "ordinary car contact attack did not finish",
    )?;
    let hull = if game.entities[car].alive() {
        None
    } else {
        if check.death.is_none() {
            check.death = Some(verify_death(battle, check)?);
        }
        view.explosion(battle, check)?
    };
    // The installed CarBomberDie FireSound references absent vcardiea/b/c.
    // Require the real authored death-FX sound; never substitute its samples.
    check.fire_sound |= view.audio.event_played(Some(car), "CarBomberDie");
    let fire_sound_missing = view.source_audio.car_bomb_fire_sound_missing();
    check.sound |= view.audio.object_fx("CarDie");
    if let Some(hull) = hull
        && check.sound
        && (check.fire_sound || fire_sound_missing)
    {
        check.sample = Some((game.tick, hull, game.object_position(hull)));
        capture.intermediate("p04-car-bomb-debris-before.png");
        time.pause();
        check.phase = Phase::Second;
    }
    Ok(())
}

fn verify_conversion(battle: &Match, check: &Check) -> Result<(), Box<dyn Error>> {
    let game = &battle.simulation;
    let car = &game.entities[check.scene.car];
    require(
        car.owner == 0
            && !game.entities[check.scene.driver].alive()
            && game
                .presentation
                .car_bomb_events
                .iter()
                .any(|event| event.source == check.scene.driver && event.target == check.scene.car),
        "native driver transfer/destruction event missing",
    )?;
    require(
        car.active_weapon(&game.catalog[car.type_index]).name == "SuicideCarBomb",
        "original CARBOMB weapon replacement missing",
    )?;
    require(
        !game.presentation.object_fx_events.iter().any(|event| {
            event.object == check.scene.driver && event.effect == "FX_TerroristExplode"
        }),
        "enter conversion incorrectly detonated the driver",
    )
}

fn verify_death(battle: &Match, check: &Check) -> Result<u64, Box<dyn Error>> {
    let game = &battle.simulation;
    let car = &game.entities[check.scene.car];
    let victim = &game.entities[check.scene.victim];
    require(
        matches!(car.death_type(), DeathType::Suicided) && !victim.alive(),
        "car contact weapon failed SUICIDED/victim death",
    )?;
    require(
        game.entities[check.scene.escort].alive(),
        "normal sight escort died in blast",
    )?;
    // TruckWork lacks SCORE/SCORE_DESTROY; the paid Worker has SCORE.
    // SH ScoreKeeper::addObjectLost/addObjectDestroyed preserve this difference.
    require(
        !game.catalog[car.type_index].scoring.destroy
            && game.catalog[victim.type_index].scoring.destroy,
        "original civilian/Worker score flags changed",
    )?;
    require(
        [
            game.players[0].statistics.units_lost,
            game.players[1].statistics.units_lost,
            game.players[0].statistics.units_destroyed,
        ] == [check.deaths[0], check.deaths[1] + 1, check.deaths[2] + 1],
        "car suicide/victim kill and loss accounting differs",
    )?;
    let points = game.catalog[victim.type_index]
        .progression
        .skill_point_value[0];
    require(
        game.players[0].skill_points == check.points + points,
        "car kill player experience differs from original Worker value",
    )?;
    require(
        game.presentation
            .shots
            .iter()
            .any(|shot| shot.source == check.scene.car && shot.target == Some(check.scene.victim)),
        "car detonation bypassed normal contact weapon shot",
    )?;
    require(
        game.presentation.weapon_fx.iter().any(|event| {
            matches!(event, generals_sim::skirmish::WeaponFxEvent::FiringSound { object, weapon, .. }
                if *object == check.scene.car && game.catalog[car.type_index]
                    .weapon_template(*weapon)
                    .is_some_and(|rules| rules.name == "SuicideCarBomb"))
        }),
        "car contact weapon did not emit its original FireSound callback",
    )?;
    Ok(game
        .presentation
        .object_fx_events
        .iter()
        .find(|event| event.object == check.scene.car && event.effect == "FX_GenericCarExplode")
        .ok_or("original non-crush car death FX absent")?
        .frame)
}
