//! Paid Dragon ground fire against original `GenericTree` placements.
#[cfg(test)]
mod tests;
mod view;
use crate::{
    capture_framing,
    control_bar::CommandAction,
    input::{self, CommandMode, Mouse},
    playtest::{CameraRig, Match},
    playtest_ui::dispatch_command,
    playtest_view::{Capture, WorldCamera},
    skirmish_verification::{advance_until, construct, friendly_entity, produce_type, require},
    source_audio::FiringAudioInspection,
    strategy_verification::template,
    terrain::Terrain,
};
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    window::PrimaryWindow,
};
use generals_sim::skirmish::{Faction, Kind, Order};
use std::error::Error;

pub(super) const fn map_name() -> &'static str {
    "Maps\\Tournament Plains\\Tournament Plains.map"
}

#[derive(PartialEq)]
enum Phase {
    Button,
    Press,
    Release,
    Issued,
    Queued,
    Birth,
    ResumeFirst,
    Motion,
    ResumeSecond,
    Drain,
    Crush,
    Stump,
    Done,
}
#[derive(Resource)]
struct Check {
    actor: usize,
    trees: Vec<usize>,
    point: [f32; 2],
    phase: Phase,
    born_after: usize,
    ember: Option<usize>,
    position: [u32; 3],
    particle: Option<(u64, u64)>,
    frame: u64,
    began: u64,
    limit: u64,
    sounds: [bool; 2],
    started: Option<f64>,
    stump: Option<usize>,
    stump_created: u64,
}

pub(super) fn prepare(app: &mut App, battle: &mut Match) -> Result<(), Box<dyn Error>> {
    let game = &mut battle.simulation;
    game.reset(Faction::China, Faction::Usa)?;
    let worker = friendly_entity(game, Kind::Builder, 0)?;
    construct(game, worker, Kind::PowerPlant, 0)?;
    construct(game, worker, Kind::SupplyCenter, 0)?;
    let factory = construct(game, worker, Kind::Factory, 0)?;
    let dragon = template(game, "ChinaTankDragon")?;
    let actor = produce_type(game, factory, dragon, 0)?;
    let trees: Vec<_> = game
        .entities
        .iter()
        .enumerate()
        .filter_map(|(id, entity)| {
            (game.catalog[entity.type_index].name == "GenericTree"
                && entity.position[0] > 3370.0
                && entity.position[0] < 3390.0
                && entity.position[1] > 925.0
                && entity.position[1] < 930.0)
                .then_some(id)
        })
        .collect();
    require(
        trees.len() == 2,
        "original Tournament Plains GenericTree pair missing",
    )?;
    let point = [
        game.entities[trees[0]].position[0],
        game.entities[trees[0]].position[1],
    ];
    // This original pair has a level east-west lane with no authored cliff cells.
    let approach = [point[0] + 65.0, point[1]];
    game.move_to(actor, approach)?;
    advance_until(
        game,
        18_000,
        "paid Dragon reaching the original tree pair",
        |game| {
            let delta =
                Vec2::from_array(game.entities[actor].position) - Vec2::from_array(approach);
            delta.length_squared() < 100.0 && !game.entities[actor].moving()
        },
    )?;
    game.stop(actor)?;
    let tree = &game.catalog[game.entities[trees[0]].type_index];
    let ember = &game.catalog[template(game, "BurningEmber")?];
    let lifetime = ember
        .behavior
        .lifetimes
        .iter()
        .map(|range| range[1])
        .max()
        .ok_or("original ember LifetimeUpdate missing")?;
    let destruction = ember
        .death_lifecycle
        .as_ref()
        .into_iter()
        .flat_map(|rules| &rules.slow)
        .map(|rules| rules.destruction_delay[0] + rules.destruction_delay[1])
        .max()
        .unwrap_or(0);
    let limit = u64::from(
        tree.behavior.flammable[0].duration
            + tree.behavior.fire_spread[0].delay[1]
            + lifetime
            + destruction
            + 2,
    );
    let began = game.tick;
    let born_after = game.entities.len();
    battle.select_objects(&[actor], true);
    app.insert_resource(Check {
        actor,
        trees,
        point,
        phase: Phase::Button,
        born_after,
        ember: None,
        position: [0; 3],
        particle: None,
        frame: 0,
        began,
        limit,
        sounds: [false; 2],
        started: None,
        stump: None,
        stump_created: 0,
    });
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    Ok(())
}

pub(super) fn register(app: &mut App) {
    app.add_systems(PreUpdate, audio);
    app.add_systems(Update, control.after(input::pointer));
    app.add_systems(
        Update,
        frame
            .after(crate::playtest::camera_controls)
            .before(crate::playtest::update_camera),
    );
    app.add_systems(
        PostUpdate,
        view::inspect.after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
}

fn audio(mut check: ResMut<Check>, audio: FiringAudioInspection) {
    let heard = audio.played([
        (check.actor, "DragonTankVoiceFireStorm"),
        (check.actor, "DragonTankWeaponLoop"),
    ]);
    for (saved, played) in check.sounds.iter_mut().zip(heard) {
        *saved |= played;
    }
}

#[derive(SystemParam)]
struct Control<'w, 's> {
    battle: ResMut<'w, Match>,
    mouse: ResMut<'w, Mouse>,
    time: ResMut<'w, Time<Virtual>>,
    capture: Res<'w, Capture>,
    clock: Res<'w, Time<Real>>,
    window: Single<'w, 's, (Entity, &'static mut Window), With<PrimaryWindow>>,
    camera: Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<WorldCamera>>,
    terrain: Res<'w, Terrain>,
    events: MessageWriter<'w, MouseButtonInput>,
    exit: MessageWriter<'w, AppExit>,
}

fn control(mut check: ResMut<Check>, mut control: Control) {
    if check.phase == Phase::Done {
        return;
    }
    let now = control.clock.elapsed_secs_f64();
    let result = if now - *check.started.get_or_insert(now) > 180.0 {
        Err("original tree fire capture timed out".into())
    } else if control.capture.ready_for_scenario() {
        progress(&mut check, &mut control)
    } else {
        Ok(())
    };
    if let Err(error) = result {
        error!("Original tree fire: {error}");
        check.phase = Phase::Done;
        control.exit.write(AppExit::error());
    }
}

fn progress(check: &mut Check, control: &mut Control) -> Result<(), Box<dyn Error>> {
    match check.phase {
        Phase::Button => {
            dispatch_command(
                &mut control.battle,
                &mut control.mouse,
                CommandAction::FireWeapon(1),
            );
            require(
                matches!(control.mouse.pending_command, CommandMode::FireWeapon(1)),
                "original Fire Wall command rejected",
            )?;
            let ground = Vec2::from_array(check.point) * 0.1;
            let world = Vec3::new(ground.x, control.terrain.sample(ground), -ground.y);
            let screen = control
                .camera
                .0
                .world_to_viewport(control.camera.1, world)?;
            control.window.1.set_cursor_position(Some(screen));
            check.phase = Phase::Press;
        }
        Phase::Press | Phase::Release => {
            let state = if check.phase == Phase::Press {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            };
            control.events.write(MouseButtonInput {
                button: MouseButton::Left,
                state,
                window: control.window.0,
            });
            check.phase = if check.phase == Phase::Press {
                Phase::Release
            } else {
                Phase::Issued
            };
        }
        Phase::Issued | Phase::Queued => {
            wait_for_command(check, &control.battle, &control.mouse, &mut control.time)?;
        }
        Phase::ResumeFirst => {
            check.phase = Phase::Motion;
            control.time.unpause();
        }
        Phase::ResumeSecond => {
            check.phase = Phase::Drain;
            control.time.unpause();
        }
        _ => {}
    }
    Ok(())
}

fn wait_for_command(
    check: &mut Check,
    battle: &Match,
    mouse: &Mouse,
    time: &mut Time<Virtual>,
) -> Result<(), Box<dyn Error>> {
    if check.phase == Phase::Issued {
        require(
            matches!(mouse.pending_command, CommandMode::Normal),
            "normal tree ground target did not admit Fire Wall",
        )?;
        // GameLogic processes the queued client command on the next logic frame.
        check.began = battle.simulation.tick;
        check.phase = Phase::Queued;
        time.unpause();
    } else if battle.simulation.tick > check.began {
        require(
            matches!(
                battle.simulation.entities[check.actor].ai.order,
                Order::FireAt { .. }
            ),
            "admitted tree ground command did not start Fire Wall on the next logic frame",
        )?;
        check.phase = Phase::Birth;
    }
    Ok(())
}

fn frame(
    check: Res<Check>,
    battle: Res<Match>,
    terrain: Res<Terrain>,
    mut camera: ResMut<CameraRig>,
) {
    let check = check.into_inner();
    let game = &battle.into_inner().simulation;
    let actor = game.object_position(check.actor);
    let tree = game.object_position(check.trees[0]);
    camera.distance = camera.settings.min_height;
    let focus = [
        actor[0].midpoint(tree[0]),
        actor[1].midpoint(tree[1]),
        tree[2],
    ];
    capture_framing::focus_on(&mut camera, terrain.into_inner(), focus);
}
