//! Production completion and actual internal-move entry/exit audio callbacks.
use super::SourceAudio;
use generals_sim::skirmish::{
    object_sounds::{Action, Event},
    sound_callbacks,
};

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) struct State {
    active: BTreeMap<usize, Playing>,
    stopped: Vec<Weak<()>>,
}
struct Playing {
    handle: Weak<()>,
    stop: Option<Arc<AtomicBool>>,
    stream: bool,
}
impl State {
    pub(super) const fn new() -> Self {
        Self {
            active: BTreeMap::new(),
            stopped: Vec::new(),
        }
    }
    fn stop(&mut self, object: usize) {
        if let Some(playing) = self.active.remove(&object) {
            if let Some(stop) = playing.stop {
                stop.store(true, Ordering::Release);
            }
            // Miles samples finish their current portion; streams stop immediately.
            if playing.stream {
                self.stopped.push(playing.handle);
            }
        }
    }
    pub(super) fn stopped(&self, handle: Option<&Arc<()>>) -> bool {
        super::handle_stopped(&self.stopped, handle)
    }
    pub(super) fn finish_stops(&mut self) {
        self.stopped.clear();
    }
    pub(super) fn reset(&mut self) {
        while let Some((&object, _)) = self.active.first_key_value() {
            self.stop(object);
        }
    }
}
impl SourceAudio {
    pub(super) fn sound_callback(
        &mut self,
        callback: &sound_callbacks::Event,
        viewer: usize,
        clear: bool,
    ) {
        if matches!(callback.kind, sound_callbacks::Kind::MoveStop) {
            self.move_sounds.stop(callback.object);
            return;
        }
        let unit = &self.units[callback.type_index];
        let mut owned = false;
        let name = match callback.kind {
            sound_callbacks::Kind::ProducedLegacy => unit.created[0].clone(),
            sound_callbacks::Kind::ProducedFirst => unit.created[1].clone(),
            sound_callbacks::Kind::MoveStart { really_damaged } => {
                let first = if really_damaged { 2 } else { 0 };
                owned = unit.movement[first].is_empty();
                unit.movement[first + usize::from(owned)].clone()
            }
            sound_callbacks::Kind::MoveStop => return,
        };
        let event = Event {
            object: callback.object,
            owner: callback.owner,
            position: callback.position,
            clear_cells: callback.clear_cells,
            name,
            action: Action::Play,
            volume: None,
        };
        if !owned {
            self.object_sound(&event, viewer, clear);
            return;
        }
        if let Some(index) = self.object_sound_request(&event, viewer, clear) {
            let request = &mut self.requests[index];
            let handle = Arc::new(());
            request.handle = Some(handle.clone());
            self.move_sounds.active.insert(
                callback.object,
                Playing {
                    handle: Arc::downgrade(&handle),
                    stop: request.looping.as_ref().map(|looping| looping.stop.clone()),
                    stream: self.events[&event.name].speech,
                },
            );
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_audio/lifecycle/installed.rs"
    ));
    use super::*;
    use crate::source_audio::{UnitAudio, data, speech_tests};
    use bevy::audio::Decodable;
    use std::sync::atomic::Ordering;
    pub(in crate::source_audio) fn audio() -> SourceAudio {
        let mut audio = speech_tests::audio();
        audio.units.push(UnitAudio {
            #[cfg(local_validation)]
            name: "original production unit".into(),
            voices: Vec::new(),
            created: ["click".into(), "click".into()],
            movement: [
                "NoSound".into(),
                "click".into(),
                "click".into(),
                String::new(),
            ],
            weapon: Vec::new(),
            weapon_loops: Vec::new(),
            rapid_fire: String::new(),
            wheels: std::array::from_fn(|_| String::new()),
            hacker: std::array::from_fn(|_| String::new()),
            capture: std::array::from_fn(|_| String::new()),
            lotus: Vec::new(),
            stealth: std::array::from_fn(|_| String::new()),
            detection_eva: std::array::from_fn(|_| String::new()),
            detectors: Vec::new(),
            contain: std::array::from_fn(|_| String::new()),
            strategy: None,
        });
        audio
    }
    fn callback(kind: sound_callbacks::Kind) -> sound_callbacks::Event {
        sound_callbacks::Event {
            object: 7,
            owner: 0,
            type_index: 0,
            position: [0.0; 3],
            clear_cells: 1,
            kind,
        }
    }
    #[test]
    fn actual_creation_callbacks_keep_owner_and_two_distinct_source_sound_calls() {
        let mut audio = audio();
        audio.sound_callback(&callback(sound_callbacks::Kind::ProducedLegacy), 0, true);
        audio.sound_callback(&callback(sound_callbacks::Kind::ProducedFirst), 0, true);
        assert_eq!(audio.requests.len(), 2);
        assert!(
            audio
                .requests
                .iter()
                .all(|request| request.object == Some(7) && request.event == "click")
        );
    }
    #[test]
    fn explicit_nosound_move_start_suppresses_loop_fallback_but_absent_start_retains_stop_handle() {
        let mut audio = audio();
        audio.events.get_mut("click").unwrap().control = data::LOOP;
        audio.sound_callback(
            &callback(sound_callbacks::Kind::MoveStart {
                really_damaged: false,
            }),
            0,
            true,
        );
        assert!(audio.requests.is_empty());
        audio.units[0].movement[0].clear();
        audio.sound_callback(
            &callback(sound_callbacks::Kind::MoveStart {
                really_damaged: false,
            }),
            0,
            true,
        );
        assert_eq!(audio.requests.len(), 1);
        let stop = audio.requests[0].looping.as_ref().unwrap().stop.clone();
        assert!(!stop.load(Ordering::Acquire));
        audio.sound_callback(&callback(sound_callbacks::Kind::MoveStop), 0, true);
        assert!(stop.load(Ordering::Acquire));
        assert!(audio.move_sounds.active.is_empty());
    }
    #[test]
    fn movement_fallback_stops_only_its_owned_loop_even_with_same_object_and_name() {
        let mut audio = audio();
        audio.units[0].movement[0].clear();
        audio.events.get_mut("click").unwrap().control = data::LOOP;
        audio.sound_callback(
            &callback(sound_callbacks::Kind::MoveStart {
                really_damaged: false,
            }),
            0,
            true,
        );
        let movement = audio.requests[0].looping.as_ref().unwrap().stop.clone();
        audio.sound_callback(&callback(sound_callbacks::Kind::ProducedFirst), 0, true);
        let production = audio.requests[1].looping.as_ref().unwrap().stop.clone();
        audio.sound_callback(&callback(sound_callbacks::Kind::MoveStop), 0, true);
        assert!(movement.load(Ordering::Acquire));
        assert!(!production.load(Ordering::Acquire));
    }

    #[test]
    fn finite_movement_fallback_owns_a_unique_handle_and_finishes_current_sample_on_exit() {
        let mut audio = audio();
        audio.units[0].movement[0].clear();
        audio.sound_callback(
            &callback(sound_callbacks::Kind::MoveStart {
                really_damaged: false,
            }),
            0,
            true,
        );
        let handle = audio.requests[0].handle.clone().unwrap();
        assert!(
            audio.move_sounds.active[&7]
                .handle
                .ptr_eq(&Arc::downgrade(&handle))
        );
        assert!(audio.requests[0].looping.is_none());
        audio.sound_callback(&callback(sound_callbacks::Kind::ProducedFirst), 0, true);
        assert!(audio.requests[1].handle.is_none());
        audio.sound_callback(&callback(sound_callbacks::Kind::MoveStop), 0, true);
        assert!(audio.move_sounds.active.is_empty());
        // stopAudioEvent sets requestStop for a sample, read only at startNextLoop.
        // The finite recording stays admitted and completes normally.
        assert!(!audio.move_sounds.stopped(Some(&handle)));
        assert_eq!(audio.requests.len(), 2);
        let request = &audio.requests[0];
        let decoded: Vec<_> = super::super::Sequence {
            samples: request.samples.clone(),
            looping: None,
            balance: None,
        }
        .decoder()
        .collect();
        assert_eq!(decoded.len(), 32);
        assert!(
            decoded
                .iter()
                .all(|sample| (*sample - 0.1).abs() < f32::EPSILON)
        );
    }
}
