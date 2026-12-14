//! `Drawable` ambient sounds, with the additional `JetAI` engine enable condition.
use super::{SourceAudio, data};
use crate::skirmish_data::{definition, field, scalar};
use bevy::prelude::Vec3;
use generals_assets::virtual_assets::VirtualAssets;
use generals_sim::skirmish::{Skirmish, UnitType, visibility::Status};
use std::{
    collections::BTreeMap,
    error::Error,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) struct State {
    sounds: Vec<[String; 4]>,
    active: BTreeMap<usize, Playing>,
    attempted: BTreeMap<usize, usize>,
    stopped: Vec<Weak<()>>,
}

struct Playing {
    category: usize,
    handle: Weak<()>,
    stop: Option<Arc<AtomicBool>>,
}

impl State {
    pub(super) const fn new() -> Self {
        Self {
            sounds: Vec::new(),
            active: BTreeMap::new(),
            attempted: BTreeMap::new(),
            stopped: Vec::new(),
        }
    }

    pub(super) fn load(
        assets: &VirtualAssets,
        catalog: &[UnitType],
    ) -> Result<Self, Box<dyn Error>> {
        let selected: Vec<_> = catalog.iter().map(|unit| unit.name.as_str()).collect();
        let (files, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
        let mut state = Self::new();
        for unit in catalog {
            let mut names = std::array::from_fn(|_| String::new());
            // Firestorm drawables already have their own source lifecycle, and
            // must not receive a second copy of the same ambient event.
            if unit.fire.is_none() {
                let object = definition(&files, "Object", &unit.name)?;
                for (index, key) in [
                    "SoundAmbient",
                    "SoundAmbientDamaged",
                    "SoundAmbientReallyDamaged",
                    "SoundAmbientRubble",
                ]
                .into_iter()
                .enumerate()
                {
                    names[index] = field(&object.lines, 0, key)
                        .map(scalar)
                        .transpose()?
                        .unwrap_or_default()
                        .into();
                }
                // Drawable falls back only for living damage states. NoSound is
                // an explicit binding and must not be replaced with pristine.
                for index in [1, 2] {
                    if names[index].is_empty() {
                        let (pristine, damaged) = names.split_at_mut(index);
                        damaged[0].clone_from(&pristine[0]);
                    }
                }
            }
            state.sounds.push(names);
        }
        Ok(state)
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.sounds.iter().flatten().map(String::as_str)
    }

    pub(super) fn validate(
        &self,
        events: &BTreeMap<String, data::Event>,
    ) -> Result<(), Box<dyn Error>> {
        for name in self
            .names()
            .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("NoSound"))
        {
            let event = events.get(name).ok_or("missing Drawable ambient sound")?;
            if !event.world || event.speech || event.restrictions & data::ST_REQUIRES_OWNER != 0 {
                return Err(format!("untranslated Drawable ambient sound {name}").into());
            }
        }
        Ok(())
    }

    pub(super) fn reset(&mut self) {
        self.retain(|_, _| false);
        self.attempted.clear();
    }

    fn retain(&mut self, keep: impl Fn(usize, usize) -> bool) {
        self.active.retain(|&id, entry| {
            let retain = keep(id, entry.category);
            if !retain {
                if let Some(stop) = &entry.stop {
                    stop.store(true, Ordering::Release);
                } else {
                    self.stopped.push(entry.handle.clone());
                }
            }
            retain
        });
    }

    pub(super) fn stopped(&self, handle: Option<&Arc<()>>) -> bool {
        super::handle_stopped(&self.stopped, handle)
    }

    pub(super) fn finish_stops(&mut self) {
        self.stopped.clear();
    }
}

fn category(game: &Skirmish, id: usize) -> usize {
    let actor = &game.entities[id];
    let thresholds = game.catalog[actor.type_index].attachment_thresholds;
    if !actor.alive() {
        3
    } else if actor.health <= actor.max_health * thresholds[1] {
        2
    } else {
        usize::from(actor.health <= actor.max_health * thresholds[0])
    }
}

fn ambient_enabled(game: &Skirmish, id: usize) -> bool {
    let actor = &game.entities[id];
    // Only JetAI controls Drawable ambient through the engine flag. Ground
    // objects and helicopters retain Drawable's default enabled state.
    game.catalog[actor.type_index].aircraft.is_none() || actor.aircraft_engine_on()
}

impl SourceAudio {
    pub(super) fn stop_aircraft_ambient(&mut self, id: usize) {
        self.aircraft.retain(|other, _| other != id);
    }

    pub(super) fn update_aircraft(&mut self, game: &Skirmish, observer: usize) {
        self.aircraft.retain(|id, previous| {
            game.entities.get(id).is_some_and(|actor| {
                actor.has_drawable() && ambient_enabled(game, id) && category(game, id) == previous
            })
        });
        self.aircraft.attempted.retain(|&id, _| {
            game.entities
                .get(id)
                .is_some_and(generals_sim::skirmish::Entity::exists)
        });
        for (id, actor) in game.entities.iter().enumerate() {
            if !actor.has_drawable() || self.map_ambient.owns(id) || !ambient_enabled(game, id) {
                continue;
            }
            // OBJECT_STATUS_MASKED suppresses collision/target acquisition, not
            // Drawable ambient audio. SpawnBehavior masks the Angry Mob nexus
            // while its original AngryMobAmbientLoop remains attached.
            let category = category(game, id);
            let name = self.aircraft.sounds[actor.type_index][category].clone();
            if actor.projectile_id().is_some()
                && self
                    .events
                    .get(&name)
                    .is_none_or(|event| event.control & data::LOOP == 0)
            {
                // One-shot projectile constructors are owned by their ordered
                // Created callback. LOOP constructors share this Drawable state.
                continue;
            }
            let [x, y, z] = game.object_position(id);
            let clear = matches!(game.visibility_cell(observer, [x, y]), Status::Clear);
            self.aircraft_sound(id, category, &name, Vec3::new(x, z, -y), clear);
        }
    }

    pub(in crate::source_audio) fn aircraft_sound(
        &mut self,
        id: usize,
        category: usize,
        name: &str,
        position: Vec3,
        clear: bool,
    ) {
        let changed = self.aircraft.attempted.insert(id, category) != Some(category);
        let Some(event) = self.events.get(name) else {
            return;
        };
        let permanent = event.control & data::LOOP != 0 && event.loop_count == 0;
        if !changed && !permanent {
            return;
        }
        // Drawable checks distance before constructing an audio request. Shroud
        // is tested later by SoundManager, after native sample/pitch RNG.
        if event.priority != 4
            && event.restrictions & data::ST_GLOBAL == 0
            && position.distance_squared(self.listener) >= event.max_range * event.max_range
        {
            self.aircraft.retain(|other, _| other != id);
            return;
        }
        if self
            .aircraft
            .active
            .get(&id)
            .is_some_and(|entry| entry.handle.strong_count() > 0)
        {
            return;
        }
        let hidden = event.priority != 4
            && event.restrictions & data::ST_GLOBAL == 0
            && event.restrictions & data::ST_SHROUDED != 0
            && !clear;
        let count = self.requests.len();
        let _ = self.queue(name, Some(id), Some(position), None, false);
        if hidden {
            self.requests.truncate(count);
        }
        if let Some(request) = self.requests.get_mut(count) {
            let handle = Arc::new(());
            self.aircraft.active.insert(
                id,
                Playing {
                    category,
                    handle: Arc::downgrade(&handle),
                    stop: request.looping.as_ref().map(|looping| looping.stop.clone()),
                },
            );
            request.handle = Some(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_audio/aircraft/remaining_installed.rs"
    ));

    #[test]
    fn drawable_one_shot_is_not_retried_until_damage_changes_even_after_failed_admission() {
        let mut audio = super::super::speech_tests::audio();
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.max_range = 100.0;
        audio.aircraft_sound(7, 0, "click", Vec3::new(100.0, 0.0, 0.0), true);
        audio.aircraft_sound(7, 0, "click", Vec3::ZERO, true);
        assert!(audio.requests.is_empty());
        audio.aircraft_sound(7, 1, "click", Vec3::ZERO, true);
        assert_eq!(audio.requests.len(), 1);
        let handle = audio.requests[0].handle.clone().unwrap();
        audio.aircraft.retain(|_, _| false);
        assert!(audio.aircraft.stopped(Some(&handle)));
        audio.requests.clear();
        audio.aircraft_sound(7, 2, "NoSound", Vec3::ZERO, true);
        audio.aircraft_sound(7, 1, "click", Vec3::ZERO, true);
        assert_eq!(audio.requests.len(), 1);
        audio.requests.clear();
        audio.aircraft_sound(7, 1, "click", Vec3::ZERO, true);
        assert!(audio.requests.is_empty());
    }

    #[test]
    fn global_drawable_ambient_bypasses_constructor_distance_and_shroud_culling() {
        let mut audio = super::super::speech_tests::audio();
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.control = data::LOOP;
        event.max_range = 100.0;
        event.restrictions = data::ST_GLOBAL | data::ST_SHROUDED;
        audio.aircraft_sound(7, 0, "click", Vec3::new(100.0, 0.0, 0.0), false);
        assert_eq!(audio.requests.len(), 1);
    }

    #[test]
    fn ambient_loop_failed_admission_retries_and_range_or_engine_stop_retires_it() {
        let mut audio = super::super::speech_tests::audio();
        let event = audio.events.get_mut("click").unwrap();
        event.control = data::LOOP | data::ALL | data::RANDOM;
        event.world = true;
        event.max_range = 100.0;
        event.restrictions = data::ST_SHROUDED;
        audio.aircraft_sound(7, 0, "click", Vec3::ZERO, false);
        assert!(audio.requests.is_empty());
        audio.aircraft_sound(7, 0, "click", Vec3::ZERO, true);
        assert_eq!(audio.requests.len(), 1);
        audio.aircraft_sound(7, 0, "click", Vec3::ZERO, true);
        assert_eq!(audio.requests.len(), 1);
        audio.requests.clear();
        audio.aircraft_sound(7, 0, "click", Vec3::ZERO, true);
        assert_eq!(audio.requests.len(), 1);
        let stop = audio.requests[0].looping.as_ref().unwrap().stop.clone();
        audio.aircraft_sound(7, 0, "click", Vec3::new(100.0, 0.0, 0.0), true);
        assert!(stop.load(Ordering::Acquire));
        audio.requests.clear();
        audio.aircraft_sound(7, 0, "click", Vec3::ZERO, true);
        audio.aircraft.reset();
        assert!(
            audio.requests[0]
                .looping
                .as_ref()
                .unwrap()
                .stop
                .load(Ordering::Acquire)
        );
    }
}
