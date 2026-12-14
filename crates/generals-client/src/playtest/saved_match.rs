//! Save/replay requests use the same installed-map loader as ordinary skirmish.
use super::{CameraRig, LoadConfiguration, Match, load_map_configured, maps, startup};
use crate::persistence::{self, PendingLoad, PendingReplay, Request, Requests, Status};
use bevy::prelude::*;
use generals_assets::virtual_assets::VirtualAssets;
use generals_sim::skirmish::{Faction, persistence as simulation};
use std::{
    error::Error,
    path::{Path, PathBuf},
    thread::JoinHandle,
};

#[derive(Resource, Clone)]
pub(super) struct Loaded {
    root: PathBuf,
    map_name: String,
    factions: Vec<Faction>,
    map_hash: [u8; 32],
    content_hash: [u8; 32],
}

impl Loaded {
    pub(super) fn new(
        root: &Path,
        map_name: &str,
        factions: &[Faction],
        assets: &VirtualAssets,
    ) -> Result<Self, Box<dyn Error>> {
        let map_hash = *blake3::hash(&assets.read(map_name)?.bytes).as_bytes();
        // Native replay binds executable and INI CRC. Also bind the exact selected
        // skirmish scripts and effective map overrides, in canonical asset order.
        let mut paths = assets.list("data/ini/")?;
        paths.extend(assets.list("data/scripts/")?);
        paths.sort();
        paths.dedup();
        let mut content = blake3::Hasher::new();
        for path in paths {
            let bytes = assets.read(&path)?.bytes;
            content.update(&u64::try_from(path.len())?.to_le_bytes());
            content.update(path.as_bytes());
            content.update(&u64::try_from(bytes.len())?.to_le_bytes());
            content.update(&bytes);
        }
        Ok(Self {
            root: root.to_owned(),
            map_name: map_name.into(),
            factions: factions.to_vec(),
            map_hash,
            content_hash: *content.finalize().as_bytes(),
        })
    }

    fn identity(&self, battle: &Match) -> Result<simulation::Identity, String> {
        simulation::identity(
            &battle.simulation,
            self.map_hash,
            self.content_hash,
            executable_identity()?,
        )
        .map_err(|error| error.to_string())
    }
}

struct Prepared {
    world: World,
    settings: crate::content::world_data::CameraSettings,
    presentation: Vec<u8>,
    replay_path: Option<PathBuf>,
}

struct Loading {
    task: JoinHandle<Result<Prepared, String>>,
    previous_pause: Option<bool>,
}

#[derive(Resource, Default)]
pub(super) struct Runtime {
    loading: Option<Loading>,
    generation: Option<u32>,
    replay_path: Option<(u32, PathBuf)>,
}

/// Port-owned paths; imported original `UserData` remains read-only.
pub fn output_root(world: &World) -> Option<PathBuf> {
    runtime_root(world).map(|root| root.join("output"))
}

pub fn runtime_root(world: &World) -> Option<&Path> {
    world
        .get_resource::<Loaded>()
        .map(|loaded| loaded.root.as_path())
        .or_else(|| {
            world
                .get_resource::<startup::Shell>()
                .map(startup::Shell::root)
        })
}

pub fn current_map_name(world: &World) -> Option<&str> {
    world
        .get_resource::<Loaded>()
        .map(|loaded| loaded.map_name.as_str())
}

fn capture(world: &mut World, description: Option<&str>) -> Result<Vec<u8>, String> {
    if world
        .get_resource::<Match>()
        .is_none_or(|battle| !battle.in_game())
    {
        return Err("Only a running skirmish can be saved".into());
    }
    let view = super::saved_view::capture(world)?;
    let loaded = world
        .get_resource::<Loaded>()
        .ok_or("No installed map identity is loaded")?;
    let battle = world
        .get_resource::<Match>()
        .ok_or("No skirmish is running")?;
    persistence::capture(
        battle,
        &loaded.identity(battle)?,
        &loaded.map_name,
        &loaded.factions,
        view,
        description,
    )
}

pub fn finish_before_transition(world: &mut World) -> Result<(), String> {
    let path = world
        .get_resource::<Match>()
        .and_then(|battle| battle.commands.recording_path.clone());
    if let Some(path) = path {
        persistence::finish_recording(&mut world.resource_mut::<Match>(), &path)?;
        let generation = world.resource::<Match>().generation;
        let finished = persistence::FinishedReplay::read(path, generation)?;
        let mut status = world.resource_mut::<Status>();
        status.recording_path = None;
        status.finished_replay = Some(finished);
    }
    Ok(())
}

pub(super) fn process(world: &mut World) {
    if world
        .resource::<Runtime>()
        .loading
        .as_ref()
        .is_some_and(|load| load.task.is_finished())
    {
        let loading = world
            .resource_mut::<Runtime>()
            .loading
            .take()
            .expect("completed save load");
        let result = loading
            .task
            .join()
            .map_err(|_| "Saved-map loader panicked".to_owned())
            .and_then(|result| result)
            .and_then(|prepared| commit(world, prepared));
        if let Err(error) = result {
            if world
                .get_resource::<Messages<AppExit>>()
                .is_none_or(Messages::is_empty)
                && let Some(paused) = loading.previous_pause
                && let Some(mut battle) = world.get_resource_mut::<Match>()
            {
                battle.paused = paused;
            }
            world.resource_mut::<Status>().error = Some(error);
        }
    }
    if world.resource::<Runtime>().loading.is_some() {
        return;
    }
    if let Some(generation) = world
        .get_resource_mut::<crate::playtest_ui::replay_controls::Controls>()
        .and_then(|mut controls| controls.take_restart())
        && let Err(error) = restart_replay(world, generation)
    {
        world.resource_mut::<Status>().error = Some(error);
    }
    let active_path = world
        .get_resource::<Match>()
        .and_then(|battle| battle.commands.recording_path.clone());
    world.resource_mut::<Status>().recording_path = active_path;
    report_replay_error(world);
    if let Some(request) = world.resource_mut::<Requests>().0.pop_front() {
        if let Err(error) = request_action(world, request) {
            world.resource_mut::<Status>().error = Some(error);
        }
        return;
    }
    let Some(battle) = world.get_resource::<Match>() else {
        return;
    };
    let generation = battle.generation;
    let new_match = battle.in_game() && world.resource::<Runtime>().generation != Some(generation);
    let ended = world
        .get_resource::<crate::playtest_ui::ResultsScreen>()
        .is_some_and(crate::playtest_ui::ResultsScreen::scores)
        || !battle.in_game()
        || battle
            .simulation
            .end_game_at
            .is_some_and(|frame| battle.simulation.tick >= frame);
    if new_match {
        {
            let mut runtime = world.resource_mut::<Runtime>();
            runtime.generation = Some(generation);
            runtime.replay_path = None;
        }
        if !world.resource::<Match>().commands.journal.active() {
            let result = output_root(world)
                .ok_or_else(|| "No save output directory is available".to_owned())
                .and_then(|root| start_recording(world, root.join("Replays/LastReplay.rep")));
            if let Err(error) = result {
                world.resource_mut::<Status>().error = Some(error);
            }
        }
    } else if ended
        && world.resource::<Status>().recording_path.is_some()
        && let Err(error) = finish_before_transition(world)
    {
        world.resource_mut::<Status>().error = Some(error);
    }
}

// RecorderClass::handleCRCMessage reports the first mismatch in the in-game
// message list and pauses logic while retaining control of the replay panel.
fn report_replay_error(world: &mut World) {
    let dialog = world
        .get_resource::<crate::playtest_ui::Menu>()
        .is_some_and(crate::playtest_ui::Menu::has_focused_dialog);
    let Some((error, mismatch, replaying, frame, pause)) =
        world.get_resource_mut::<Match>().and_then(|mut battle| {
            let error = battle.commands.replay_error.take()?;
            let pause = !dialog && !battle.promotions_open;
            Some((
                error,
                battle.commands.journal.take_mismatch(pause),
                battle.commands.journal.replaying(),
                battle.simulation.tick,
                pause,
            ))
        })
    else {
        return;
    };
    eprintln!("{error}");
    if !replaying {
        world.resource_mut::<Status>().error = Some(error);
        return;
    }
    if let Some(mismatch) = mismatch {
        let data = world.get_resource::<crate::control_bar::UiData>();
        let message = data
            .map_or("Game has detected a mismatch.", |data| {
                data.label("GUI:CRCMismatch")
            })
            .to_owned();
        let template = data
            .and_then(|data| data.labels.get("gui:crcmismatchdetails"))
            .map_or("InGame:%8.8X Replay:%8.8X Frame:%d", String::as_str);
        let details = mismatch.details(template);
        eprintln!("{details}");
        if let Some(mut notifications) =
            world.get_resource_mut::<crate::hud::notifications::Notifications>()
        {
            notifications.add(message, mismatch.frame);
            notifications.add(details, mismatch.frame);
        }
        if let Some(mut controls) =
            world.get_resource_mut::<crate::playtest_ui::replay_controls::Controls>()
        {
            if pause {
                controls.pause_on_mismatch();
            }
            world.resource_mut::<Match>().paused = false;
        }
    } else if let Some(mut notifications) =
        world.get_resource_mut::<crate::hud::notifications::Notifications>()
    {
        notifications.add(error, frame);
    }
}

fn restart_replay(world: &mut World, generation: u32) -> Result<(), String> {
    let Some(battle) = world.get_resource::<Match>() else {
        return Ok(());
    };
    if battle.generation != generation || !battle.commands.journal.replaying() {
        return Ok(());
    }
    let path = world
        .resource::<Runtime>()
        .replay_path
        .as_ref()
        .filter(|(loaded_generation, _)| *loaded_generation == generation)
        .map(|(_, path)| path.clone())
        .ok_or("The current replay has no loaded filename")?;
    // QuitMenu::restartMissionMenu reopens Recorder.currentReplayFilename.
    // Reuse normal staged admission: changed or missing files cannot replace the scene.
    world
        .resource_mut::<Requests>()
        .0
        .push_back(Request::PlayReplay(path));
    Ok(())
}

fn request_action(world: &mut World, request: Request) -> Result<(), String> {
    match request {
        Request::Save { path, description } => {
            let bytes = capture(world, description.as_deref())?;
            persistence::save(&path, &bytes)?;
            world.resource_mut::<Status>().message = Some("Game saved".into());
            Ok(())
        }
        Request::CreateSave { path, description } => {
            let bytes = capture(world, description.as_deref())?;
            persistence::create_save(&path, &bytes)?;
            world.resource_mut::<Status>().message = Some("Game saved".into());
            Ok(())
        }
        Request::Load(path) => start_load(world, Load::Save(persistence::load(&path)?)),
        Request::PlayReplay(path) => {
            start_load(world, Load::Replay(persistence::load_replay(&path)?, path))
        }
    }
}

fn start_recording(world: &mut World, path: PathBuf) -> Result<(), String> {
    let bytes = capture(world, None)?;
    persistence::begin_recording(&mut world.resource_mut::<Match>(), bytes)?;
    world.resource_mut::<Match>().commands.recording_path = Some(path.clone());
    let mut status = world.resource_mut::<Status>();
    status.recording_path = Some(path);
    status.finished_replay = None;
    Ok(())
}

enum Load {
    Save(PendingLoad),
    Replay(PendingReplay, PathBuf),
}
impl Load {
    const fn initial(&self) -> &PendingLoad {
        match self {
            Self::Save(load) => load,
            Self::Replay(load, _) => &load.initial,
        }
    }
}

fn start_load(world: &mut World, load: Load) -> Result<(), String> {
    if world
        .get_resource::<startup::Shell>()
        .is_some_and(startup::Shell::loading)
    {
        return Err("Wait for the current map load to finish".into());
    }
    let root = world
        .get_resource::<Loaded>()
        .map(|loaded| loaded.root.clone())
        .or_else(|| {
            world
                .get_resource::<startup::Shell>()
                .map(|shell| shell.root().to_owned())
        })
        .ok_or("No installed game root is available")?;
    let preferences = world
        .get_resource::<crate::settings::options_preferences::Preferences>()
        .cloned()
        .ok_or("Game preferences are unavailable")?;
    let overlay = world
        .get_resource::<crate::content::content_overlay::ContentOverlay>()
        .cloned();
    let previous_pause = world.get_resource_mut::<Match>().map(|mut battle| {
        let previous = battle.paused;
        battle.paused = true;
        previous
    });
    let task = std::thread::spawn(move || {
        let mut prepared = World::new();
        prepared.insert_resource(preferences);
        if let Some(overlay) = overlay {
            prepared.insert_resource(overlay);
        }
        let settings = load_map_configured(
            &mut prepared,
            &root,
            &LoadConfiguration::normal(load.initial().factions()),
            load.initial().map_name(),
            false,
        )
        .map_err(|error| error.to_string())?;
        let mut battle = prepared
            .remove_resource::<Match>()
            .expect("fresh loaded match");
        load.initial().reconstruct(&mut battle.simulation)?;
        let identity = prepared.resource::<Loaded>().identity(&battle)?;
        let baseline = battle.simulation;
        // No resource/scene from the current match is touched by failed admission.
        let (restored, replay_path) = match load {
            Load::Save(load) => (load.restore(baseline, &identity)?, None),
            Load::Replay(load, path) => (load.restore(baseline, &identity)?, Some(path)),
        };
        // The real load created all installed resources. Reuse that match shell;
        // the owned baseline moved into restore, so reconstruct Match from result.
        let (mut restored_battle, presentation) = restored.into_match();
        if replay_path.is_none() {
            // The SaveLoad popup's pause is transient; explicit Load resumes play.
            restored_battle.paused = false;
        }
        prepared.insert_resource(restored_battle);
        super::saved_view::validate(&presentation, &prepared)?;
        Ok(Prepared {
            world: prepared,
            settings,
            presentation,
            replay_path,
        })
    });
    world.resource_mut::<Runtime>().loading = Some(Loading {
        task,
        previous_pause,
    });
    world.resource_mut::<Status>().message = Some("Loading saved match".into());
    Ok(())
}

fn commit(world: &mut World, mut prepared: Prepared) -> Result<(), String> {
    finish_before_transition(world)?;
    let generation = world
        .get_resource::<Match>()
        .map_or(1, |battle| battle.generation.wrapping_add(1));
    prepared.world.resource_mut::<Match>().generation = generation;
    prepared
        .world
        .resource_mut::<Match>()
        .commands
        .rebind(generation);
    crate::source_audio::retire_map_players(world);
    maps::clear_scene(world);
    startup::install_resources(world, &mut prepared.world);
    world.insert_resource(CameraRig {
        motion: crate::playtest::CameraMotion::default(),
        focus: Vec2::ZERO,
        distance: prepared.settings.max_height,
        generation: u32::MAX,
        settings: prepared.settings,
    });
    if let Err(error) = maps::setup_scene(world)
        .map_err(|error| error.to_string())
        .and_then(|()| super::saved_view::restore(world, &prepared.presentation))
    {
        // Bytes and compatibility were validated before commit. Failure here is
        // an engine/scene invariant, not a rejected file with an intact old match.
        world.write_message(AppExit::error());
        return Err(format!(
            "Saved scene installation failed after validation: {error}"
        ));
    }
    let replay = prepared.replay_path.is_some();
    {
        let mut runtime = world.resource_mut::<Runtime>();
        runtime.generation = Some(generation);
        runtime.replay_path = prepared.replay_path.take().map(|path| (generation, path));
    }
    world.resource_mut::<Status>().message = Some(
        if replay {
            "Replay started"
        } else {
            "Game loaded"
        }
        .into(),
    );
    // RecorderClass stays NONE after loading a save; only a new skirmish begins recording.
    let mut status = world.resource_mut::<Status>();
    status.finished_replay = None;
    status.recording_path = None;
    Ok(())
}

pub fn executable_identity() -> Result<[u8; 32], String> {
    use std::io::Read;
    static IDENTITY: std::sync::OnceLock<Result<[u8; 32], String>> = std::sync::OnceLock::new();
    IDENTITY
        .get_or_init(|| {
            let path = std::env::current_exe().map_err(|error| error.to_string())?;
            let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            let mut hash = blake3::Hasher::new();
            let mut buffer = vec![0_u8; 64 * 1024];
            loop {
                let length = file.read(&mut buffer).map_err(|error| error.to_string())?;
                if length == 0 {
                    break;
                }
                hash.update(&buffer[..length]);
            }
            Ok(*hash.finalize().as_bytes())
        })
        .clone()
}

pub(super) fn finish_on_exit(world: &mut World) {
    if world
        .get_resource::<Messages<AppExit>>()
        .is_some_and(|events| !events.is_empty())
        && let Err(error) = finish_before_transition(world)
    {
        error!("Unable to finalize replay before exit: {error}");
        world.resource_mut::<Status>().error = Some(error);
    }
}

#[cfg(all(test, local_validation))]
mod installed_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/saved_match_tests.rs"
    ));
}
