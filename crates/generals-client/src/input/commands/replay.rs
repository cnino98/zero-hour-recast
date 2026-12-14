//! SH `Recorder::update` / `writeToFile`: logic-frame ordered command admission.
use super::Message;
use crate::{input::Mouse, persistence::encoded_size, playtest::Match};
use generals_sim::skirmish::{persistence as simulation, special_power::queries::Query};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

// Recorder.cpp REPLAY_CRC_INTERVAL at the pinned SH revision.
const CHECKSUM_INTERVAL: u64 = 100;

#[derive(Serialize, Deserialize)]
pub struct Frame {
    tick: u64,
    selected: Vec<usize>,
    retaliation: Vec<bool>,
    end_game_at: Option<u64>,
    commands: Vec<u8>,
    checksum: Option<[u8; 32]>,
    power_queries: Vec<Query>,
}

#[derive(Serialize, Deserialize)]
pub struct Recording {
    pub(crate) finished_unix_seconds: u64,
    pub(crate) initial: Vec<u8>,
    frames: VecDeque<Frame>,
    final_tick: u64,
    final_checksum: [u8; 32],
    final_retaliation: Vec<bool>,
    final_end_game_at: Option<u64>,
    final_power_queries: Vec<Query>,
}

#[derive(Default)]
pub enum Checkpoints {
    #[default]
    Checking,
    Pending(Mismatch),
    Reported,
}

pub struct Mismatch {
    pub(crate) frame: u64,
    played: u32,
    recorded: u32,
}

impl Mismatch {
    pub(crate) fn details(&self, template: &str) -> String {
        template
            .replacen("%8.8X", &format!("{:08X}", self.played), 1)
            .replacen("%8.8X", &format!("{:08X}", self.recorded), 1)
            .replacen("%d", &self.frame.to_string(), 1)
    }
}

#[derive(Default)]
pub enum Journal {
    #[default]
    Idle,
    Recording {
        recording: Recording,
        pending: Option<(Frame, u64)>,
        bytes: u64,
    },
    Playback {
        recording: Recording,
        expected: Option<[u8; 32]>,
        checks: Checkpoints,
    },
    Finished,
}

impl Journal {
    pub(crate) const fn active(&self) -> bool {
        !matches!(self, Self::Idle)
    }
    pub(crate) const fn replaying(&self) -> bool {
        matches!(self, Self::Playback { .. } | Self::Finished)
    }

    pub(crate) fn record(
        initial: Vec<u8>,
        game: &mut generals_sim::skirmish::Skirmish,
    ) -> Result<Self, String> {
        game.set_replay_power_queries(false);
        let recording = Recording {
            finished_unix_seconds: crate::persistence::wall_time_seconds()?,
            initial,
            frames: VecDeque::new(),
            final_tick: game.tick,
            final_checksum: simulation::digest(game).map_err(|error| error.to_string())?,
            final_retaliation: simulation::retaliation(game).to_vec(),
            final_end_game_at: game.end_game_at,
            final_power_queries: Vec::new(),
        };
        let shared_names = game
            .catalog
            .iter()
            .flat_map(|unit| &unit.special_powers)
            .filter(|power| power.timer.shared)
            .map(|power| power.name.as_str())
            .collect();
        let bytes = recording.initial_budget(&shared_names)?;
        Ok(Self::Recording {
            recording,
            pending: None,
            bytes,
        })
    }

    pub(crate) fn playback(recording: Recording, initial_tick: u64) -> Result<Self, String> {
        if recording
            .frames
            .front()
            .map_or(recording.final_tick, |frame| frame.tick)
            != initial_tick
        {
            return Err("Replay command stream does not begin at its saved initial frame".into());
        }
        let mut previous = None;
        for frame in &recording.frames {
            if previous.is_some_and(|tick: u64| tick.checked_add(1) != Some(frame.tick)) {
                return Err("Replay frames are not consecutive".into());
            }
            previous = Some(frame.tick);
        }
        if previous.is_some_and(|tick| tick.checked_add(1) != Some(recording.final_tick)) {
            return Err("Replay final frame does not follow its commands".into());
        }
        Ok(Self::Playback {
            recording,
            expected: None,
            checks: Checkpoints::Checking,
        })
    }

    pub(crate) fn before(
        &mut self,
        battle: &mut Match,
        _mouse: &mut Mouse,
    ) -> Result<bool, String> {
        match self {
            Self::Idle => Ok(true),
            Self::Finished => Ok(false),
            Self::Recording {
                recording,
                pending,
                bytes,
            } => record_before(recording, pending, *bytes, battle),
            Self::Playback {
                recording,
                expected,
                ..
            } => {
                let Some(frame) = recording.frames.pop_front() else {
                    check_final(recording, &mut battle.simulation)?;
                    *self = Self::Finished;
                    return Ok(false);
                };
                if frame.tick != battle.simulation.tick {
                    return Err(format!(
                        "Replay diverged before frame {} (actual {})",
                        frame.tick, battle.simulation.tick
                    ));
                }
                let mut messages: Vec<Message> = crate::persistence::decode_value(&frame.commands)?;
                super::validate::messages(&messages, &battle.simulation)?;
                for message in &mut messages {
                    message.generation = battle.generation;
                }
                if frame
                    .selected
                    .iter()
                    .any(|&id| id >= battle.simulation.entities.len())
                {
                    return Err("Replay selection references an absent object".into());
                }
                simulation::restore_retaliation(&mut battle.simulation, &frame.retaliation)
                    .map_err(|error| error.to_string())?;
                battle
                    .simulation
                    .apply_shared_power_queries(&frame.power_queries)
                    .map_err(str::to_owned)?;
                battle.simulation.set_replay_power_queries(false);
                battle.simulation.end_game_at = frame.end_game_at;
                battle.selected = frame.selected;
                battle.commands.pending = messages;
                *expected = frame.checksum;
                Ok(true)
            }
        }
    }

    pub(crate) fn after(
        &mut self,
        game: &mut generals_sim::skirmish::Skirmish,
    ) -> Result<bool, String> {
        // Logic-generated queries are reproduced by the simulation. Replay UI
        // queries outside this boundary must remain read-only, even while paused.
        game.set_replay_power_queries(self.replaying());
        match self {
            Self::Recording {
                recording,
                pending,
                bytes,
            } => {
                let (mut frame, committed_bytes) = pending
                    .take()
                    .ok_or("Replay recorder has no admitted frame")?;
                if frame.tick.checked_add(1) != Some(game.tick) {
                    return Err("Simulation did not complete exactly one recorded frame".into());
                }
                if game.tick.is_multiple_of(CHECKSUM_INTERVAL) {
                    frame.checksum =
                        Some(simulation::digest(game).map_err(|error| error.to_string())?);
                }
                recording.frames.push_back(frame);
                *bytes = committed_bytes;
                Ok(true)
            }
            Self::Playback {
                recording,
                expected,
                checks,
            } => {
                if let Some(recorded) = expected.take() {
                    let played = simulation::digest(game).map_err(|error| error.to_string())?;
                    if played != recorded && matches!(checks, Checkpoints::Checking) {
                        // The port compares the complete digest. The native HUD
                        // displays two eight-digit hex values for the first mismatch.
                        let prefix = |bytes: [u8; 32]| {
                            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
                        };
                        *checks = Checkpoints::Pending(Mismatch {
                            frame: game.tick,
                            played: prefix(played),
                            recorded: prefix(recorded),
                        });
                        return Err(format!("Replay state diverged at frame {}", game.tick));
                    }
                }
                if recording.frames.is_empty() {
                    check_final(recording, game)?;
                    *self = Self::Finished;
                    return Ok(false);
                }
                Ok(true)
            }
            Self::Idle | Self::Finished => Ok(!matches!(self, Self::Finished)),
        }
    }

    pub(crate) const fn take_mismatch(&mut self, pause: bool) -> Option<Mismatch> {
        let Self::Playback { checks, .. } = self else {
            return None;
        };
        let next = if pause {
            Checkpoints::Reported
        } else {
            Checkpoints::Checking
        };
        if matches!(checks, Checkpoints::Pending(_))
            && let Checkpoints::Pending(mismatch) = std::mem::replace(checks, next)
        {
            Some(mismatch)
        } else {
            None
        }
    }

    pub(crate) fn cancel_frame(&mut self) -> Result<(), String> {
        match self {
            Self::Recording {
                recording, pending, ..
            } => {
                if let Some((frame, _)) = pending.take() {
                    recording.final_power_queries.extend(frame.power_queries);
                }
                Ok(())
            }
            Self::Playback { .. } => {
                Err("Replay attempted a frame after the simulation stopped".into())
            }
            Self::Idle | Self::Finished => Ok(()),
        }
    }

    pub(crate) fn finish(
        &mut self,
        game: &mut generals_sim::skirmish::Skirmish,
    ) -> Result<&Recording, String> {
        let Self::Recording {
            recording, pending, ..
        } = self
        else {
            return Err("No replay recording is active".into());
        };
        if pending.is_some() {
            return Err("Cannot finish replay inside a logic frame".into());
        }
        recording.finished_unix_seconds = crate::persistence::wall_time_seconds()?;
        recording.final_tick = game.tick;
        recording.final_retaliation = simulation::retaliation(game).to_vec();
        recording.final_end_game_at = game.end_game_at;
        recording
            .final_power_queries
            .extend(game.take_shared_power_queries());
        recording.final_checksum = simulation::digest(game).map_err(|error| error.to_string())?;
        Ok(recording)
    }
}

const SIZE_LIMIT: &str = "Replay reached the supported file size; stop recording before continuing";

impl Recording {
    fn initial_budget(&self, shared_names: &BTreeSet<&str>) -> Result<u64, String> {
        // The frame count is fixed-width. Reserve the optional final deadline
        // even when the initial snapshot predates the victory countdown.
        let mut bytes = encoded_size(self)?;
        if self.final_end_game_at.is_none() {
            bytes += encoded_size(&0_u64)?;
        }
        // A UI query can start each shared timer once per player after the
        // last logic step. Keep room to finish even if the next step is refused.
        let owners = u64::try_from(self.final_retaliation.len()).map_err(|e| e.to_string())?;
        for name in shared_names {
            let query = encoded_size(&(0_usize, name, 0_u32))?;
            bytes = query
                .checked_mul(owners)
                .and_then(|extra| bytes.checked_add(extra))
                .ok_or(SIZE_LIMIT)?;
        }
        if bytes > simulation::MAX_BYTES {
            return Err(SIZE_LIMIT.into());
        }
        Ok(bytes)
    }
}

impl Frame {
    fn committed_size(&self, previous: u64) -> Result<u64, String> {
        let mut size = encoded_size(self)?;
        // The digest is appended only after this logic step succeeds. The
        // Option tag already occupies one byte in the pending frame.
        if self
            .tick
            .checked_add(1)
            .is_some_and(|tick| tick.is_multiple_of(CHECKSUM_INTERVAL))
        {
            size += encoded_size(&[0_u8; 32])?;
        }
        previous
            .checked_add(size)
            .filter(|&total| total <= simulation::MAX_BYTES)
            .ok_or_else(|| SIZE_LIMIT.into())
    }
}

fn record_before(
    recording: &mut Recording,
    pending: &mut Option<(Frame, u64)>,
    bytes: u64,
    battle: &mut Match,
) -> Result<bool, String> {
    if pending.is_some() {
        return Err("Replay recorder crossed an incomplete frame".into());
    }
    // Stale scene messages are rejected by the ordinary admission guard.
    battle
        .commands
        .pending
        .retain(|message| message.generation == battle.generation);
    let commands = crate::persistence::encode_value(&battle.commands.pending)?;
    let mut power_queries = std::mem::take(&mut recording.final_power_queries);
    power_queries.extend(battle.simulation.take_shared_power_queries());
    let frame = Frame {
        tick: battle.simulation.tick,
        selected: battle.selected.clone(),
        retaliation: simulation::retaliation(&battle.simulation).to_vec(),
        end_game_at: battle.simulation.end_game_at,
        commands,
        checksum: None,
        power_queries,
    };
    match frame.committed_size(bytes) {
        Ok(size) => *pending = Some((frame, size)),
        Err(error) => {
            recording.final_power_queries.extend(frame.power_queries);
            return Err(error);
        }
    }
    Ok(true)
}

fn check_final(
    recording: &Recording,
    game: &mut generals_sim::skirmish::Skirmish,
) -> Result<(), String> {
    game.apply_shared_power_queries(&recording.final_power_queries)
        .map_err(str::to_owned)?;
    simulation::restore_retaliation(game, &recording.final_retaliation)
        .map_err(|error| error.to_string())?;
    game.end_game_at = recording.final_end_game_at;
    if game.tick != recording.final_tick
        || simulation::digest(game).map_err(|error| error.to_string())? != recording.final_checksum
    {
        return Err(format!(
            "Replay final state diverged at frame {}",
            game.tick
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn recording(frames: VecDeque<Frame>, final_tick: u64) -> Recording {
        Recording {
            finished_unix_seconds: 0,
            initial: Vec::new(),
            frames,
            final_tick,
            final_checksum: [0; 32],
            final_retaliation: Vec::new(),
            final_end_game_at: None,
            final_power_queries: Vec::new(),
        }
    }
    #[test]
    fn frame_budget_includes_recording_metadata_deadline_and_post_step_checksum() {
        let mut stream = recording(VecDeque::new(), 98);
        stream.initial = vec![1, 2, 3];
        stream.final_retaliation = vec![false, true];
        let mut budget = stream.initial_budget(&BTreeSet::new()).unwrap();
        stream.final_end_game_at = Some(175);
        for tick in [98, 99, 100] {
            let mut frame = Frame {
                tick,
                selected: vec![8, 9],
                retaliation: vec![true, false],
                end_game_at: None,
                commands: vec![5, 7],
                checksum: None,
                power_queries: Vec::new(),
            };
            let next = frame.committed_size(budget).unwrap();
            let cost = next - budget;
            assert_eq!(
                frame.committed_size(simulation::MAX_BYTES - cost).unwrap(),
                simulation::MAX_BYTES
            );
            assert!(
                frame
                    .committed_size(simulation::MAX_BYTES - cost + 1)
                    .is_err()
            );
            if tick == 99 {
                frame.checksum = Some([7; 32]);
            }
            stream.frames.push_back(frame);
            stream.final_tick = tick + 1;
            let actual = crate::persistence::encode_value(&stream).unwrap();
            assert_eq!(next, u64::try_from(actual.len()).unwrap());
            budget = next;
        }
    }

    #[test]
    fn canceled_frame_retains_terminal_timer_queries_without_charging_a_command_frame() {
        let mut stream = recording(VecDeque::new(), 42);
        stream.final_retaliation = vec![true, false];
        stream.final_end_game_at = Some(75);
        let budget = stream.initial_budget(&BTreeSet::from(["Spectre"])).unwrap();
        let queries = (0..2_usize)
            .map(|owner| {
                let bytes = crate::persistence::encode_value(&(owner, "Spectre", 42_u32)).unwrap();
                crate::persistence::decode_value(&bytes).unwrap()
            })
            .collect();
        let frame = Frame {
            tick: 42,
            selected: Vec::new(),
            retaliation: vec![true, false],
            end_game_at: Some(75),
            commands: vec![0; 8],
            checksum: None,
            power_queries: queries,
        };
        let next = frame.committed_size(budget).unwrap();
        let mut journal = Journal::Recording {
            recording: stream,
            pending: Some((frame, next)),
            bytes: budget,
        };
        journal.cancel_frame().unwrap();
        let Journal::Recording {
            recording,
            pending,
            bytes,
        } = journal
        else {
            panic!("recording stopped")
        };
        assert!(pending.is_none());
        assert_eq!(bytes, budget);
        assert_eq!(recording.final_power_queries.len(), 2);
        assert_eq!(
            u64::try_from(crate::persistence::encode_value(&recording).unwrap().len()).unwrap(),
            budget
        );
    }

    #[test]
    fn replay_admission_binds_both_empty_and_nonempty_streams_to_initial_snapshot_frame() {
        assert!(Journal::playback(recording(VecDeque::new(), 10), 9).is_err());
        assert!(Journal::playback(recording(VecDeque::new(), 10), 10).is_ok());
        let frame = || Frame {
            tick: 11,
            selected: Vec::new(),
            retaliation: Vec::new(),
            end_game_at: None,
            commands: Vec::new(),
            checksum: None,
            power_queries: Vec::new(),
        };
        assert!(Journal::playback(recording(VecDeque::from([frame()]), 12), 10).is_err());
        assert!(Journal::playback(recording(VecDeque::from([frame()]), 12), 11).is_ok());
    }
}
