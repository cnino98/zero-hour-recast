//! Custom-map observer tracking through paid scouts, ordinary sale and real UI clicks.
mod view;
use crate::{
    capture_framing,
    control_bar::UiData,
    playtest::{CameraRig, Match},
    playtest_ui::{ResultsScreen, observer},
    playtest_view::Capture,
    skirmish_verification::{friendly_entity, produce, require},
    terrain::Terrain,
};
use bevy::{
    ecs::system::SystemParam,
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
    window::PrimaryWindow,
};
use generals_sim::skirmish::{
    Faction, Kind, OpponentDifficulty, PlayerSlot, Skirmish, visibility::Status,
};
use std::error::Error;

pub const fn map_name() -> &'static str {
    "user-maps/p04observermemory/p04observermemory.map"
}

#[derive(PartialEq)]
enum Phase {
    Initial,
    FirstFog,
    SecondFog,
    Sale,
    FirstImage,
    WaitFirst,
    SelectSecond,
    SecondImage,
    WaitSecond,
    RevealStart,
    Reveal,
    Final,
    Done,
}
struct Click {
    name: String,
    player: Option<usize>,
    stage: u8,
}
#[derive(Resource)]
struct Check {
    target: usize,
    scouts: [usize; 2],
    homes: [[f32; 2]; 2],
    approach: [f32; 2],
    focus: [f32; 3],
    phase: Phase,
    click: Option<Click>,
    first: Option<view::Snapshot>,
    second: Option<view::Snapshot>,
    started: Option<f64>,
}

pub fn prepare(app: &mut App, battle: &mut Match) -> Result<(), Box<dyn Error>> {
    require(
        battle.simulation.player_observer_enabled(),
        "custom map did not enable original observer tracking",
    )?;
    battle.start_slots(
        (0..4)
            .map(|owner| PlayerSlot {
                faction: Some(Faction::Usa),
                occupied: true,
                difficulty: (owner != 0).then_some(OpponentDifficulty::Easy),
                team: None,
                start: None,
                color: Some(owner),
            })
            .collect(),
    );
    let game = &mut battle.simulation;
    require(
        battle.started && game.slots.len() == 4,
        "ordinary four-player setup failed",
    )?;
    let target = friendly_entity(game, Kind::CommandCenter, 0)?;
    let centers = [
        friendly_entity(game, Kind::CommandCenter, 1)?,
        friendly_entity(game, Kind::CommandCenter, 2)?,
    ];
    let homes = centers.map(|id| game.entities[id].position);
    let scouts = [
        produce(game, centers[0], Kind::Builder, 1)?,
        produce(game, centers[1], Kind::Builder, 2)?,
    ];
    let focus = game.object_position(target);
    let radius = game.catalog[game.entities[target].type_index]
        .geometry
        .major
        + 60.0;
    let approach = [focus[0] + radius, focus[1]];
    for scout in scouts {
        game.move_to(scout, approach)?;
    }
    for _ in 0..9000 {
        if [1, 2].into_iter().all(|owner| seen(game, owner, target)) {
            break;
        }
        if game.tick.is_multiple_of(30) {
            for scout in scouts {
                game.move_to(scout, approach)?;
            }
        }
        game.step();
    }
    require(
        [1, 2].into_iter().all(|owner| seen(game, owner, target)),
        "paid native dozers did not scout the original command center",
    )?;
    require(
        !game.defeated.iter().take(4).any(|&defeated| defeated),
        "observer preparation lost a player",
    )?;
    app.insert_resource(Check {
        target,
        scouts,
        homes,
        approach,
        focus,
        phase: Phase::Initial,
        click: None,
        first: None,
        second: None,
        started: None,
    });
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    println!(
        "Custom observer fixture: original Fallen Empire, local GameData observer tracking enabled; two paid USA dozers scouted target {target}"
    );
    Ok(())
}

fn seen(game: &Skirmish, owner: usize, target: usize) -> bool {
    matches!(
        game.visibility_status(owner, target),
        Status::Clear | Status::Partial
    )
}

pub fn register(app: &mut App) {
    app.add_systems(First, advance)
        .add_systems(
            Update,
            frame
                .after(crate::playtest::camera_controls)
                .before(crate::playtest::update_camera),
        )
        .add_systems(
            PostUpdate,
            view::inspect.after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
        );
}

#[derive(SystemParam)]
struct Controls<'w, 's> {
    battle: ResMut<'w, Match>,
    data: Res<'w, UiData>,
    screen: Res<'w, ResultsScreen>,
    window: Single<'w, 's, (Entity, &'static mut Window), With<PrimaryWindow>>,
    mouse: MessageWriter<'w, MouseButtonInput>,
}

fn advance(
    mut check: ResMut<Check>,
    mut controls: Controls,
    capture: Res<Capture>,
    clock: Res<Time<Real>>,
    mut time: ResMut<Time<Virtual>>,
    mut exit: MessageWriter<AppExit>,
) {
    if check.phase == Phase::Done {
        return;
    }
    let capture = capture.into_inner();
    let now = clock.into_inner().elapsed_secs_f64();
    let result = if now - *check.started.get_or_insert(now) > 420.0 {
        Err("native observer memory scenario timed out".into())
    } else {
        progress(&mut check, &mut controls, capture, &mut time)
    };
    if let Err(error) = result {
        error!("Observer memory capture: {error}");
        check.phase = Phase::Done;
        exit.write(AppExit::error());
    }
}

fn progress(
    check: &mut Check,
    controls: &mut Controls,
    capture: &Capture,
    time: &mut Time<Virtual>,
) -> Result<(), Box<dyn Error>> {
    if check.click.is_some() {
        return click(check, controls);
    }
    let game = &mut controls.battle.simulation;
    require(
        game.end_game_at.is_none(),
        "observer scenario reached a global result",
    )?;
    match check.phase {
        Phase::Initial if capture.ready_for_scenario() => {
            game.move_to(check.scouts[0], check.homes[0])?;
            time.unpause();
            check.phase = Phase::FirstFog;
        }
        Phase::FirstFog if matches!(game.visibility_status(1, check.target), Status::Fogged) => {
            require(
                seen(game, 2, check.target),
                "second scout lost sight before first snapshot",
            )?;
            game.move_to(check.scouts[1], check.homes[1])?;
            check.phase = Phase::SecondFog;
        }
        Phase::SecondFog if matches!(game.visibility_status(2, check.target), Status::Fogged) => {
            require(
                matches!(game.visibility_status(1, check.target), Status::Fogged),
                "first viewer regained target",
            )?;
            game.sell(0, check.target)?;
            check.phase = Phase::Sale;
        }
        Phase::Sale
            if !game.entities[check.target].exists()
                && game.defeated[0]
                && !controls.screen.local_defeat() =>
        {
            time.pause();
            observer::populate(&mut controls.battle);
            select(check, &controls.battle, Some(1))?;
            check.phase = Phase::FirstImage;
        }
        Phase::WaitFirst if capture.ready_for_scenario() => {
            select(check, &controls.battle, None)?;
            check.phase = Phase::SelectSecond;
        }
        Phase::SelectSecond => {
            select(check, &controls.battle, Some(2))?;
            check.phase = Phase::SecondImage;
        }
        Phase::WaitSecond if capture.ready_for_scenario() => {
            select(check, &controls.battle, None)?;
            check.phase = Phase::RevealStart;
        }
        Phase::RevealStart => {
            game.move_to(check.scouts[0], check.approach)?;
            time.unpause();
            check.phase = Phase::Reveal;
        }
        Phase::Reveal if seen(game, 1, check.target) => {
            require(
                matches!(game.visibility_status(2, check.target), Status::Fogged),
                "second viewer leaked the reveal",
            )?;
            time.pause();
            select(check, &controls.battle, Some(1))?;
            check.phase = Phase::Final;
        }
        _ => {}
    }
    Ok(())
}

fn select(check: &mut Check, battle: &Match, player: Option<usize>) -> Result<(), Box<dyn Error>> {
    let name = if let Some(player) = player {
        let index = battle
            .observer_players
            .iter()
            .position(|&owner| owner == player)
            .ok_or("observer list lost the requested surviving player")?;
        format!("ButtonPlayer{index}")
    } else {
        "ButtonCancel".into()
    };
    check.click = Some(Click {
        name,
        player,
        stage: 0,
    });
    Ok(())
}

fn click(check: &mut Check, controls: &mut Controls) -> Result<(), Box<dyn Error>> {
    let click = check
        .click
        .as_mut()
        .expect("pending original observer click");
    match click.stage {
        0 => {
            let point = controls.data.observer.windows[&click.name].area.center();
            let window = &mut controls.window.1;
            let scale = Vec2::new(window.width() / 800.0, window.height() / 600.0);
            window.set_cursor_position(Some(point * scale));
        }
        1 | 2 => {
            controls.mouse.write(MouseButtonInput {
                button: MouseButton::Left,
                state: if click.stage == 1 {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                },
                window: controls.window.0,
            });
        }
        3 => {
            require(
                controls.battle.observer_look_at_player == click.player
                    && controls.battle.observer_player == click.player,
                "real observer button did not select or end the enabled source follow",
            )?;
            check.click = None;
            return Ok(());
        }
        _ => unreachable!(),
    }
    click.stage += 1;
    Ok(())
}

fn frame(check: Res<Check>, terrain: Res<Terrain>, mut camera: ResMut<CameraRig>) {
    camera.distance = camera.settings.max_height;
    capture_framing::focus_on(&mut camera, terrain.into_inner(), check.into_inner().focus);
}
