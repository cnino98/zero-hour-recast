//! Local save/replay orchestration; shell and renderer own presentation capture/restore.
//!
//! Save only at a completed logic-frame boundary. A load is prepared and validated
//! against a fresh installed map before the prepared match replaces the live scene.
use crate::{
    input::commands::{
        Queue,
        replay::{Journal, Recording},
    },
    playtest::Match,
};
use bevy::prelude::Resource;
use bincode::Options;
use generals_sim::skirmish::{Skirmish, persistence as simulation};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

mod finished_replay;
mod storage;
pub use finished_replay::FinishedReplay;

pub enum Request {
    Save {
        path: PathBuf,
        description: Option<String>,
    },
    CreateSave {
        path: PathBuf,
        description: Option<String>,
    },
    Load(PathBuf),
    PlayReplay(PathBuf),
}

#[derive(Resource, Default)]
pub struct Requests(pub(crate) std::collections::VecDeque<Request>);

#[derive(Resource, Default)]
pub struct Status {
    pub(crate) message: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) recording_path: Option<PathBuf>,
    pub(crate) finished_replay: Option<FinishedReplay>,
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_little_endian()
        .reject_trailing_bytes()
        .with_limit(simulation::MAX_BYTES)
}
pub fn encode_value<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    codec().serialize(value).map_err(|error| error.to_string())
}
pub fn encoded_size(value: &impl Serialize) -> Result<u64, String> {
    codec()
        .serialized_size(value)
        .map_err(|error| error.to_string())
}

pub fn decode_value<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    codec()
        .deserialize(bytes)
        .map_err(|error| error.to_string())
}

#[derive(Serialize, Deserialize)]
struct State {
    map_name: String,
    description: Option<String>,
    created_unix_seconds: u64,
    factions: Vec<generals_sim::skirmish::Faction>,
    reconstruction: simulation::Reconstruction,
    simulation: Vec<u8>,
    commands: Queue,
    selected: Vec<usize>,
    logic_selection: Vec<usize>,
    observer_player: Option<usize>,
    observer_look_at_player: Option<usize>,
    observer_players: Vec<usize>,
    opponent_difficulty: Option<generals_sim::skirmish::OpponentDifficulty>,
    opponent_faction: generals_sim::skirmish::Faction,
    game_speed: u8,
    paused: bool,
    // Versioned presentation bytes are supplied and checked by the real scene owner.
    // This includes camera, UI/placement, animation, particle/ghost and visual RNG state.
    presentation: Vec<u8>,
}

pub struct FileInfo {
    pub(crate) map: String,
    pub(crate) description: Option<String>,
    pub(crate) version: String,
    pub(crate) created_unix_seconds: u64,
    pub(crate) frame: u64,
    pub(crate) identity: simulation::Identity,
    pub(crate) elapsed_seconds: u64,
    pub(crate) format_compatible: bool,
}

pub struct PendingLoad {
    state: State,
    pub(crate) metadata: simulation::Metadata,
}

pub struct Restored {
    state: State,
    simulation: Skirmish,
}

impl PendingLoad {
    pub(crate) fn map_name(&self) -> &str {
        &self.state.map_name
    }
    pub(crate) fn factions(&self) -> &[generals_sim::skirmish::Faction] {
        &self.state.factions
    }
    pub(crate) fn reconstruct(&self, baseline: &mut Skirmish) -> Result<(), String> {
        self.state
            .reconstruction
            .apply(baseline)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn restore(
        self,
        baseline: Skirmish,
        identity: &simulation::Identity,
    ) -> Result<Restored, String> {
        let simulation = simulation::restore(&self.state.simulation, baseline, identity)
            .map_err(|error| error.to_string())?;
        let state = self.state;
        if state
            .selected
            .iter()
            .chain(&state.logic_selection)
            .any(|&id| id >= simulation.entities.len())
            || state
                .observer_player
                .is_some_and(|owner| owner >= simulation.players.len())
            || state
                .observer_look_at_player
                .is_some_and(|owner| owner >= simulation.players.len())
            || state
                .observer_players
                .iter()
                .any(|&owner| owner >= simulation.players.len())
            || state.commands.executing
        {
            return Err("Saved client selection, observer or command boundary is invalid".into());
        }
        state.commands.validate(&simulation)?;
        Ok(Restored { state, simulation })
    }
}

impl Restored {
    pub(crate) fn into_match(self) -> (Match, Vec<u8>) {
        let state = self.state;
        let battle = Match {
            simulation: self.simulation,
            commands: state.commands,
            selected: state.selected,
            logic_selection: state.logic_selection,
            observer_player: state.observer_player,
            observer_look_at_player: state.observer_look_at_player,
            observer_players: state.observer_players,
            opponent_difficulty: state.opponent_difficulty,
            opponent_faction: state.opponent_faction,
            game_speed: state.game_speed,
            started: true,
            paused: state.paused,
            generation: 0,
            placing: None,
            promotions_open: false,
        };
        (battle, state.presentation)
    }
}

/// The caller supplies the actual chosen map name and complete presentation capture.
pub fn capture(
    battle: &Match,
    identity: &simulation::Identity,
    map_name: &str,
    factions: &[generals_sim::skirmish::Faction],
    presentation: Vec<u8>,
    description: Option<&str>,
) -> Result<Vec<u8>, String> {
    if !battle.in_game() || battle.commands.executing {
        return Err("Save requires a completed match frame".into());
    }
    let commands = decode_value(&encode_value(&battle.commands)?)?;
    let state = State {
        created_unix_seconds: wall_time_seconds()?,
        map_name: map_name.into(),
        description: description.map(str::to_owned),
        factions: factions.to_vec(),
        reconstruction: simulation::Reconstruction::capture(&battle.simulation),
        simulation: simulation::encode(&battle.simulation, identity)
            .map_err(|error| error.to_string())?,
        commands,
        selected: battle.selected.clone(),
        logic_selection: battle.logic_selection.clone(),
        observer_player: battle.observer_player,
        observer_look_at_player: battle.observer_look_at_player,
        observer_players: battle.observer_players.clone(),
        opponent_difficulty: battle.opponent_difficulty,
        opponent_faction: battle.opponent_faction,
        game_speed: battle.game_speed,
        paused: battle.paused,
        presentation,
    };
    storage::pack(storage::SAVE_MAGIC, &state)
}

pub fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    prepare(bytes)?;
    storage::write_atomic(path, bytes)
}

pub fn create_save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    prepare(bytes)?;
    storage::write_new(path, bytes)
}

pub fn prepare(bytes: &[u8]) -> Result<PendingLoad, String> {
    let state: State = decode_value(storage::unpack(storage::SAVE_MAGIC, bytes)?)?;
    let metadata = simulation::inspect(&state.simulation).map_err(|error| error.to_string())?;
    Ok(PendingLoad { state, metadata })
}

pub fn load(path: &Path) -> Result<PendingLoad, String> {
    prepare(&storage::read(path)?)
}

pub fn begin_recording(battle: &mut Match, initial: Vec<u8>) -> Result<(), String> {
    if !battle.in_game() || battle.commands.executing {
        return Err("Recording requires a completed skirmish frame".into());
    }
    if battle.commands.journal.active() {
        return Err("A replay or recording is already active".into());
    }
    let pending = prepare(&initial)?;
    if pending.metadata.frame != battle.simulation.tick
        || simulation::encode(&battle.simulation, &pending.metadata.identity)
            .map_err(|error| error.to_string())?
            != pending.state.simulation
    {
        return Err("Replay initial snapshot is not the current frame".into());
    }
    battle.commands.journal = Journal::record(initial, &mut battle.simulation)?;
    battle.commands.replay_error = None;
    Ok(())
}

pub fn finish_recording(battle: &mut Match, path: &Path) -> Result<(), String> {
    let recording = battle.commands.journal.finish(&mut battle.simulation)?;
    let bytes = storage::pack(storage::REPLAY_MAGIC, recording)?;
    storage::write_atomic(path, &bytes)?;
    battle.commands.journal = Journal::Idle;
    battle.commands.recording_path = None;
    Ok(())
}

pub struct PendingReplay {
    pub(crate) initial: PendingLoad,
    recording: Recording,
}

pub fn load_replay(path: &Path) -> Result<PendingReplay, String> {
    let bytes = storage::read(path)?;
    let recording: Recording = decode_value(storage::unpack(storage::REPLAY_MAGIC, &bytes)?)?;
    let initial = prepare(&recording.initial)?;
    Ok(PendingReplay { initial, recording })
}

impl PendingReplay {
    pub(crate) fn restore(
        self,
        baseline: Skirmish,
        identity: &simulation::Identity,
    ) -> Result<Restored, String> {
        let mut restored = self.initial.restore(baseline, identity)?;
        restored.state.commands.journal =
            Journal::playback(self.recording, restored.simulation.tick)?;
        restored.simulation.set_replay_power_queries(true);
        restored.state.paused = false;
        Ok(restored)
    }
}

/// Run before direct map/reset transitions while the original logic state exists.
pub fn finish_for_transition(battle: &mut Match) -> Result<(), String> {
    if let Some(path) = battle.commands.recording_path.clone() {
        finish_recording(battle, &path)?;
    }
    battle.commands.journal = Journal::Idle;
    battle.commands.replay_error = None;
    Ok(())
}

/// Browser metadata uses the same bounded decoding and integrity checks as loading.
pub fn file_info(path: &Path, replay: bool) -> Result<FileInfo, String> {
    let (pending, elapsed_seconds, frame, version) = if replay {
        // Both recording formats retain this bounded prefix. Metadata remains
        // readable without migrating or admitting an old command stream.
        let bytes = storage::read(path)?;
        let (version, payload) = storage::inspect(storage::REPLAY_MAGIC, &bytes)?;
        let (finished, initial, frames): (u64, &[u8], u64) = codec()
            .allow_trailing_bytes()
            .deserialize(payload)
            .map_err(|error| error.to_string())?;
        if frames > simulation::MAX_BYTES {
            return Err("Invalid replay frame count".into());
        }
        let pending = prepare(initial)?;
        let elapsed = finished.saturating_sub(pending.state.created_unix_seconds);
        (pending, elapsed, frames, version)
    } else {
        let pending = load(path)?;
        let frame = pending.metadata.frame;
        (pending, 0, frame, storage::VERSION)
    };
    Ok(FileInfo {
        map: pending.state.map_name,
        description: pending.state.description,
        version: format!(
            "Recast {} / format {} / simulation {}",
            pending.metadata.identity.engine,
            version,
            simulation::inspect_version(&pending.state.simulation)
                .map_err(|error| error.to_string())?
        ),
        created_unix_seconds: pending.state.created_unix_seconds,
        frame,
        identity: pending.metadata.identity,
        elapsed_seconds,
        format_compatible: version
            == storage::version(if replay {
                storage::REPLAY_MAGIC
            } else {
                storage::SAVE_MAGIC
            }),
    })
}

pub fn wall_time_seconds() -> Result<u64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| error.to_string())
}

pub fn executable_identity() -> Result<[u8; 32], String> {
    crate::playtest::saved_match::executable_identity()
}

pub fn current_map_name(world: &bevy::prelude::World) -> Option<&str> {
    crate::playtest::saved_match::current_map_name(world)
}

#[cfg(all(test, local_validation))]
mod installed_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/persistence_tests.rs"
    ));
}
