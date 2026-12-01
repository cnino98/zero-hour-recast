//! Native placed Drawable ambient: custom info, damage fallback and permanent retry.
use super::{SourceAudio, data};
use bevy::prelude::Vec3;
use generals_assets::virtual_assets::VirtualAssets;
use generals_sim::skirmish::{Skirmish, map_ambient::Placement, visibility::Status};
use std::{
    error::Error,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
mod tests;

pub(super) struct State {
    bindings: Vec<Binding>,
    stopped: Vec<Weak<()>>,
}

struct Binding {
    sounds: [String; 4],
    custom: Option<String>,
    enabled: bool,
    initial_enabled: bool,
    category: Option<usize>,
    object: Option<usize>,
    owner: Option<usize>,
    playing: Option<Playing>,
}

struct Playing {
    handle: Weak<()>,
    stop: Option<Arc<AtomicBool>>,
}

impl State {
    pub(super) const fn new() -> Self {
        Self {
            bindings: Vec::new(),
            stopped: Vec::new(),
        }
    }

    pub(super) fn reset(&mut self) {
        for binding in &mut self.bindings {
            retire(binding, &mut self.stopped);
            binding.enabled = binding.initial_enabled;
            binding.category = None;
        }
    }

    pub(super) fn stopped(&self, handle: Option<&Arc<()>>) -> bool {
        handle.is_some_and(|handle| {
            self.stopped
                .iter()
                .any(|old| old.ptr_eq(&Arc::downgrade(handle)))
        })
    }

    pub(super) fn owns_handle(&self, handle: Option<&Arc<()>>) -> bool {
        handle.is_some_and(|handle| {
            self.bindings.iter().any(|binding| {
                binding
                    .playing
                    .as_ref()
                    .is_some_and(|playing| playing.handle.ptr_eq(&Arc::downgrade(handle)))
            })
        })
    }

    pub(super) fn owns(&self, id: usize) -> bool {
        self.bindings
            .iter()
            .any(|binding| binding.object == Some(id))
    }

    pub(super) fn finish_stops(&mut self) {
        self.stopped.clear();
    }
}

fn retire(binding: &mut Binding, stopped: &mut Vec<Weak<()>>) {
    if let Some(playing) = binding.playing.take() {
        if let Some(stop) = playing.stop {
            stop.store(true, Ordering::Release);
        } else {
            stopped.push(playing.handle);
        }
    }
}

const fn permanent(event: &data::Event) -> bool {
    event.control & data::LOOP != 0 && event.loop_count == 0
}

fn customize(event: &mut data::Event, placement: &Placement) -> Result<bool, Box<dyn Error>> {
    if !placement.customized {
        return Ok(false);
    }
    // AudioEventInfo::m_minVolume has no read in this source profile. The
    // override still marks infoModified and therefore creates a unique event.
    let mut modified = placement.min_volume.is_some();
    if let Some(looping) = placement.looping {
        modified = true;
        if looping {
            event.control |= data::LOOP;
        } else {
            event.control &= !data::LOOP;
        }
    }
    if event.control & data::LOOP != 0
        && let Some(count) = placement.loop_count
    {
        modified = true;
        if count != 0 {
            return Err("unsupported nonzero objectSoundAmbientLoopCount".into());
        }
        event.loop_count = 0;
    }
    if let Some(volume) = placement.volume {
        event.volume = volume;
        modified = true;
    }
    if let Some(range) = placement.min_range {
        event.min_range = range;
        modified = true;
    }
    if let Some(range) = placement.max_range {
        event.max_range = range;
        modified = true;
    }
    if let Some(priority) = placement.priority {
        event.priority = u8::try_from(priority)?;
        modified = true;
    }
    if event.volume < 0.0 || event.min_range < 0.0 || event.max_range < 0.0 {
        return Err("unsupported negative custom ambient volume or range".into());
    }
    Ok(modified)
}

const fn local_audience(event: &data::Event, owner: Option<usize>, viewer: usize) -> bool {
    if event.restrictions & (data::ST_PLAYER | data::ST_REQUIRES_OWNER) == 0 {
        return true;
    }
    match (owner, event.restrictions & data::ST_PLAYER != 0) {
        (Some(owner), true) => owner == viewer,
        (Some(_), false) => false,
        (None, _) => event.restrictions & data::ST_REQUIRES_OWNER == 0,
    }
}

fn custom_event(
    event: &data::Event,
    placement: &Placement,
    ordinal: usize,
) -> Result<Option<data::Event>, Box<dyn Error>> {
    let mut event = event.clone();
    if !customize(&mut event, placement)? && placement.name.is_none() {
        return Ok(None);
    }
    // Ordered native placement supplies this adapter's stable Drawable identity.
    event.name = format!(" CUSTOM {ordinal} {}", event.name);
    Ok(Some(event))
}

impl SourceAudio {
    pub fn load_map_ambient(
        &mut self,
        assets: &VirtualAssets,
        game: &Skirmish,
    ) -> Result<(), Box<dyn Error>> {
        self.map_ambient.reset();
        self.map_ambient.bindings.clear();
        let definitions = data::definitions(assets)?;
        for (ordinal, placement) in game.map_ambient().iter().enumerate() {
            for name in placement.sounds.iter().chain(placement.name.iter()) {
                if name.is_empty()
                    || name.eq_ignore_ascii_case("NoSound")
                    || self.events.contains_key(name)
                {
                    continue;
                }
                let event = definitions
                    .get(name)
                    .ok_or_else(|| format!("Missing placed ambient AudioEvent {name}"))?;
                data::load_event(assets, &self.settings, event, &mut self.samples)?;
                self.events.insert(name.clone(), event.clone());
            }
            for name in placement.sounds.iter().chain(placement.name.iter()) {
                if let Some(event) = self.events.get(name)
                    && event.restrictions & data::ST_REQUIRES_OWNER != 0
                    && event.restrictions & data::ST_PLAYER == 0
                {
                    return Err(
                        format!("{name}: unsupported ALLIES/ENEMIES ambient audience").into(),
                    );
                }
            }
            let base = placement.name.as_deref().unwrap_or(&placement.sounds[0]);
            let mut custom = placement.name.clone();
            if (placement.name.is_some() || placement.customized)
                && let Some(event) = self.events.get(base)
                && let Some(event) = custom_event(event, placement, ordinal)?
            {
                custom = Some(event.name.clone());
                self.events.insert(event.name.clone(), event);
            }
            let enabled = placement.name.as_deref() != Some("")
                && placement.enabled.unwrap_or_else(|| {
                    self.events
                        .get(custom.as_deref().unwrap_or(base))
                        .is_none_or(permanent)
                });
            let object = game.map_ambient_object(&placement.object);
            self.map_ambient.bindings.push(Binding {
                sounds: placement.sounds.clone(),
                custom,
                enabled,
                initial_enabled: enabled,
                category: None,
                object: object.and_then(|(id, _, _, _)| id),
                owner: object.map(|(_, _, _, owner)| owner),
                playing: None,
            });
        }
        Ok(())
    }

    pub(super) fn stop_map_ambient(&mut self, id: usize) {
        for binding in &mut self.map_ambient.bindings {
            if binding.object == Some(id) {
                binding.enabled = false;
                retire(binding, &mut self.map_ambient.stopped);
            }
        }
    }

    pub(super) fn update_map_ambient(&mut self, game: &Skirmish, viewer: usize) {
        for (index, placement) in game.map_ambient().iter().enumerate() {
            let Some((id, [x, y, z], category, owner)) = game.map_ambient_object(&placement.object)
            else {
                retire(
                    &mut self.map_ambient.bindings[index],
                    &mut self.map_ambient.stopped,
                );
                continue;
            };
            self.map_ambient.bindings[index].object = id;
            self.map_ambient.bindings[index].owner = Some(owner);
            let clear = matches!(game.visibility_cell(viewer, [x, y]), Status::Clear);
            self.map_ambient_sound(index, category, Vec3::new(x, z, -y), clear, viewer);
        }
    }

    fn map_ambient_sound(
        &mut self,
        index: usize,
        category: usize,
        position: Vec3,
        clear: bool,
        viewer: usize,
    ) {
        let binding = &mut self.map_ambient.bindings[index];
        let changed = binding.category.is_some_and(|old| old != category);
        let first = binding.category.is_none();
        if changed {
            retire(binding, &mut self.map_ambient.stopped);
        }
        binding.category = Some(category);
        if (!binding.enabled && !changed)
            || binding
                .playing
                .as_ref()
                .is_some_and(|entry| entry.handle.strong_count() > 0)
        {
            return;
        }
        let name = if category != 3
            && let Some(custom) = &binding.custom
        {
            custom.clone()
        } else if (category == 1 || category == 2) && binding.sounds[category].is_empty() {
            binding.sounds[0].clone()
        } else {
            binding.sounds[category].clone()
        };
        let Some(event) = self.events.get(&name) else {
            return;
        };
        if !first && !changed && !permanent(event) {
            return;
        }
        if event.priority != 4
            && event.restrictions & data::ST_GLOBAL == 0
            && position.distance_squared(self.listener) >= event.max_range * event.max_range
        {
            return;
        }
        // Fixed-profile GameAudio rejects audience before filename/play RNG.
        if !local_audience(event, binding.owner, viewer) {
            return;
        }
        let hidden = event.world
            && event.priority != 4
            && event.restrictions & data::ST_SHROUDED != 0
            && !clear;
        let count = self.requests.len();
        let _ = self.queue(
            &name,
            self.map_ambient.bindings[index].object,
            Some(position),
            None,
            false,
        );
        if hidden {
            self.requests.truncate(count);
        }
        if let Some(request) = self.requests.get_mut(count) {
            let handle = Arc::new(());
            self.map_ambient.bindings[index].playing = Some(Playing {
                handle: Arc::downgrade(&handle),
                stop: request.looping.as_ref().map(|entry| entry.stop.clone()),
            });
            request.handle = Some(handle);
        }
    }
}
