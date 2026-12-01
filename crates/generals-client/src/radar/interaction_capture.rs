//! Ordinary damage feedback and a real radar-targeted original Satellite button.
mod setup;
mod view;
use crate::{
    capture_framing,
    control_bar::UiData,
    input::{self, CommandMode, Mouse},
    playtest::{CameraRig, Match},
    playtest_ui::{dispatch_command, selected_command},
    playtest_view::Capture,
    skirmish_verification::require,
    source_audio::FiringAudioInspection,
    terrain::Terrain,
};
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    window::PrimaryWindow,
};
use generals_sim::skirmish::visibility::AttackKind;
use std::error::Error;

const POWER: &str = "SpecialPowerSpySatellite";
#[derive(PartialEq)]
enum Phase {
    Move,
    Approach,
    Damage,
    Alert,
    Button,
    Press,
    Release,
    Power,
    Done,
}
#[derive(Resource)]
struct Check {
    scene: setup::Scene,
    phase: Phase,
    heard: [bool; 3],
    glow: [bool; 2],
    warning: Option<u64>,
    clicked: [f32; 2],
    first: usize,
    started: Option<f64>,
}

pub const fn map_name() -> &'static str {
    "Maps\\Fallen Empire\\Fallen Empire.map"
}

pub fn prepare(app: &mut App, battle: &mut Match) -> Result<(), Box<dyn Error>> {
    let scene = setup::prepare(battle)?;
    battle.select_objects(&[scene.structure], true);
    app.insert_resource(Check {
        scene,
        phase: Phase::Move,
        heard: [false; 3],
        glow: [false; 2],
        warning: None,
        clicked: [0.0; 2],
        first: battle.simulation.entities.len(),
        started: None,
    });
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    Ok(())
}

pub fn register(app: &mut App) {
    app.add_systems(PreUpdate, hear);
    app.add_systems(Update, control.after(super::input).after(input::pointer));
    app.add_systems(
        Update,
        frame
            .after(crate::playtest::camera_controls)
            .before(crate::playtest::update_camera),
    );
    app.add_systems(
        PostUpdate,
        view::inspect
            .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
            .after(bevy::ui::UiSystems::PostLayout),
    );
}

fn hear(mut check: ResMut<Check>, audio: FiringAudioInspection) {
    // Original RadarEvent has no Sounds; only its visual event is observable.
    let played = audio.ambient([
        "RadarNotifyStructureUnderAttack",
        "RangerVoiceBaseAttack",
        "SpySatellite",
    ]);
    for (saved, heard) in check.heard.iter_mut().zip(played) {
        *saved |= heard;
    }
}

#[derive(SystemParam)]
struct Control<'w, 's> {
    battle: ResMut<'w, Match>,
    mouse: ResMut<'w, Mouse>,
    time: ResMut<'w, Time<Virtual>>,
    clock: Res<'w, Time<Real>>,
    capture: Res<'w, Capture>,
    radar: Res<'w, super::Radar>,
    ui: Res<'w, UiData>,
    window: Single<'w, 's, (Entity, &'static mut Window), With<PrimaryWindow>>,
    events: MessageWriter<'w, MouseButtonInput>,
    exit: MessageWriter<'w, AppExit>,
}

fn control(mut check: ResMut<Check>, mut control: Control) {
    if check.phase == Phase::Done || !control.capture.ready_for_scenario() {
        return;
    }
    let now = control.clock.elapsed_secs_f64();
    let result = if now - *check.started.get_or_insert(now) > 180.0 {
        Err(format!(
            "radar interaction timed out: warning={:?}, audio={:?}, glow={:?}",
            check.warning, check.heard, check.glow
        )
        .into())
    } else {
        progress(&mut check, &mut control)
    };
    if let Err(error) = result {
        error!("Original radar interaction: {error}");
        check.phase = Phase::Done;
        control.exit.write(AppExit::error());
    }
}

fn progress(check: &mut Check, control: &mut Control) -> Result<(), Box<dyn Error>> {
    let game = &mut control.battle.simulation;
    match check.phase {
        Phase::Move => {
            game.move_to(
                check.scene.attacker,
                game.entities[check.scene.structure].position,
            )?;
            control.time.unpause();
            check.phase = Phase::Approach;
        }
        Phase::Approach if game.visible_to(1, check.scene.structure) => {
            game.attack(check.scene.attacker, check.scene.structure)?;
            check.phase = Phase::Damage;
        }
        Phase::Damage => {
            if let Some(event) = game.presentation.radar_attack_events.iter().find(|event| {
                event.owner == 0
                    && matches!(event.kind, AttackKind::Structure)
                    && event.position[..2] == game.entities[check.scene.structure].position
            }) {
                require(
                    game.entities[check.scene.structure].health < check.scene.health,
                    "radar warning lacks actual paid weapon damage",
                )?;
                check.warning = Some(event.frame);
                game.move_to(check.scene.attacker, check.scene.retreat)?;
                check.phase = Phase::Alert;
            }
        }
        Phase::Button => issue(check, control)?,
        Phase::Press | Phase::Release => {
            let pressed = check.phase == Phase::Press;
            control.events.write(MouseButtonInput {
                button: MouseButton::Left,
                state: if pressed {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
                window: control.window.0,
            });
            check.phase = if pressed {
                Phase::Release
            } else {
                Phase::Power
            };
        }
        Phase::Power => {
            control.time.unpause();
        }
        _ => {}
    }
    Ok(())
}

fn issue(check: &mut Check, control: &mut Control) -> Result<(), Box<dyn Error>> {
    control.battle.select_objects(&[check.scene.center], true);
    let action = (1..=14)
        .filter_map(|slot| selected_command(&control.battle, &control.ui, slot))
        .find(|command| command.action.power() == Some(POWER))
        .ok_or("original Satellite command button absent")?
        .action;
    dispatch_command(&mut control.battle, &mut control.mouse, action);
    require(
        matches!(control.mouse.pending_command, CommandMode::Power { caster, name, target_object: false, .. } if caster == check.scene.center && name == POWER),
        "original Satellite button rejected",
    )?;
    let target = Vec2::from_array(control.battle.simulation.entities[check.scene.target].position);
    let bounds = super::area(&control.ui, &control.window.1, control.radar.world);
    let cursor = super::projection::world_pixel(target, bounds, control.radar.world);
    check.clicked = control
        .radar
        .mouse_world(&control.ui, &control.window.1, cursor)
        .ok_or("target is outside actual original radar")?
        .to_array();
    control.window.1.set_cursor_position(Some(cursor));
    check.phase = Phase::Press;
    Ok(())
}

fn frame(
    check: Res<Check>,
    battle: Res<Match>,
    capture: Res<Capture>,
    terrain: Res<Terrain>,
    mut camera: ResMut<CameraRig>,
) {
    if !capture.into_inner().ready_for_scenario() {
        return;
    }
    let check = check.into_inner();
    let battle = battle.into_inner();
    let id = if matches!(
        check.phase,
        Phase::Move | Phase::Approach | Phase::Damage | Phase::Alert
    ) {
        check.scene.structure
    } else {
        check.scene.target
    };
    camera.distance = camera.settings.max_height;
    capture_framing::focus_on(
        &mut camera,
        terrain.into_inner(),
        battle.simulation.object_position(id),
    );
}
