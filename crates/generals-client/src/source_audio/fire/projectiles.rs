//! Original projectile Drawable ambient one-shots, bound to their projectiles.
use super::{State, data};
use crate::{
    skirmish_data::{definition, field, scalar},
    source_audio::SourceAudio,
};
use bevy::prelude::Vec3;
use generals_assets::virtual_assets::VirtualAssets;
use generals_sim::skirmish::{
    ProjectileFxEvent, ProjectileFxStage, Skirmish, UnitType, visibility::Status,
};
use std::{collections::BTreeMap, error::Error};

impl State {
    pub(in crate::source_audio) fn load(
        assets: &VirtualAssets,
        catalog: &[UnitType],
    ) -> Result<Self, Box<dyn Error>> {
        let selected: Vec<_> = catalog.iter().map(|unit| unit.name.as_str()).collect();
        let (files, _) = crate::skirmish_data::source_files::effective(assets, &selected)?;
        let mut state = Self::new();
        for (kind, unit) in catalog.iter().enumerate() {
            for slot in 0..unit.weapon_template_count() {
                let Some(weapon) = unit
                    .weapon_template(slot)
                    .filter(|weapon| !weapon.name.is_empty())
                else {
                    continue;
                };
                let weapon = definition(&files, "Weapon", &weapon.name)?;
                let Some(name) = field(&weapon.lines, 0, "ProjectileObject")
                    .map(scalar)
                    .transpose()?
                else {
                    continue;
                };
                if name.eq_ignore_ascii_case("None") {
                    continue;
                }
                let object = definition(&files, "Object", name)?;
                let Some(sound) = field(&object.lines, 0, "SoundAmbient")
                    .map(scalar)
                    .transpose()?
                else {
                    continue;
                };
                if sound.is_empty() || sound.eq_ignore_ascii_case("NoSound") {
                    continue;
                }
                state.projectiles.insert((kind, slot), sound.into());
            }
        }
        Ok(state)
    }

    pub(in crate::source_audio) fn names<'a>(
        &'a self,
        catalog: &'a [UnitType],
    ) -> impl Iterator<Item = &'a str> {
        catalog
            .iter()
            .filter_map(|unit| unit.fire.as_ref())
            .map(|rules| rules.ambient.as_str())
            .chain(self.projectiles.values().map(String::as_str))
            .filter(|name| !name.is_empty())
    }

    pub(in crate::source_audio) fn validate_projectiles(
        &self,
        events: &BTreeMap<String, data::Event>,
    ) -> Result<(), Box<dyn Error>> {
        for name in self.projectiles.values() {
            let event = events
                .get(name)
                .ok_or("missing original projectile ambient sound")?;
            if !event.world || event.speech || event.restrictions & data::ST_PLAYER != 0 {
                return Err(format!("untranslated projectile ambient controls for {name}").into());
            }
        }
        Ok(())
    }
}

impl SourceAudio {
    pub fn projectile(&mut self, game: &Skirmish, event: &ProjectileFxEvent, observer: usize) {
        if !matches!(event.stage, ProjectileFxStage::Created) {
            return;
        }
        let kind = event.weapon_type;
        let Some(name) = self
            .fires
            .projectiles
            .get(&(kind, event.weapon_index))
            .cloned()
        else {
            return;
        };
        let [x, y, z] = event.position;
        let clear = matches!(game.visibility_cell(observer, [x, y]), Status::Clear);
        if self.events[&name].control & data::LOOP != 0
            && let Some(object) = game
                .projectiles
                .iter()
                .find(|projectile| projectile.id == event.projectile)
                .and_then(|projectile| projectile.object)
        {
            self.aircraft_sound(object, 0, &name, Vec3::new(x, z, -y), clear);
            return;
        }
        self.projectile_ambient(event.projectile, &name, Vec3::new(x, z, -y), clear);
    }

    fn projectile_ambient(&mut self, id: u64, name: &str, position: Vec3, clear: bool) {
        let event = &self.events[name];
        // Drawable constructor tries one-shot ambient only once. Its update
        // retries only permanent loops, even if range/shroud/output rejected it.
        if event.priority != 4
            && event.restrictions & data::ST_GLOBAL == 0
            && position.distance_squared(self.listener) >= event.max_range * event.max_range
        {
            return;
        }
        let hidden = event.priority != 4
            && event.restrictions & data::ST_GLOBAL == 0
            && event.restrictions & data::ST_SHROUDED != 0
            && !clear;
        let count = self.requests.len();
        let _ = self.queue(name, None, Some(position), None, false);
        if hidden {
            self.requests.truncate(count);
        }
        if let Some(request) = self.requests.get_mut(count) {
            request.projectile = Some(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_projectile_ambient_bypasses_shroud_and_constructor_range() {
        let mut audio = crate::source_audio::speech_tests::audio();
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.max_range = 100.0;
        event.restrictions = data::ST_GLOBAL | data::ST_SHROUDED;
        audio.projectile_ambient(4, "click", Vec3::new(100.0, 0.0, 0.0), false);
        assert_eq!(audio.requests.len(), 1);
        assert_eq!(audio.requests[0].projectile, Some(4));
    }

    #[test]
    fn shell_sound_range_precedes_rng_and_hidden_admission_follows_rng() {
        let mut hidden = crate::source_audio::speech_tests::audio();
        let mut audible = crate::source_audio::speech_tests::audio();
        for audio in [&mut hidden, &mut audible] {
            let event = audio.events.get_mut("click").unwrap();
            event.world = true;
            event.max_range = 100.0;
            event.restrictions = data::ST_SHROUDED;
            event.pitch = [0.8, 1.2];
        }
        hidden.projectile_ambient(4, "click", Vec3::new(100.0, 0.0, 0.0), true);
        assert!(hidden.requests.is_empty());
        hidden.projectile_ambient(5, "click", Vec3::ZERO, false);
        audible.projectile_ambient(5, "click", Vec3::ZERO, true);
        assert!(hidden.requests.is_empty());
        assert_eq!(audible.requests[0].projectile, Some(5));
        assert_eq!(audible.requests[0].object, None);
        assert_eq!(
            hidden.random.lock().unwrap().index(10_000),
            audible.random.lock().unwrap().index(10_000)
        );
    }
}
