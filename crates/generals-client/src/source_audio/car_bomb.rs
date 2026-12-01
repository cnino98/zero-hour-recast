//! `CommandXlat` adds the driver's voice after the converted vehicle's response.
use super::{SourceAudio, Voice};
use crate::skirmish_data::{definition, field, scalar};
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::error::Error;

pub(super) fn sounds(assets: &VirtualAssets) -> Result<[String; 3], Box<dyn Error>> {
    let files = [content::scan(assets.read("data/ini/miscaudio.ini")?)?];
    let lines = &definition(&files, "MiscAudio", "")?.lines;
    let sound = |key| -> Result<String, Box<dyn Error>> {
        Ok(field(lines, 0, key)
            .map(scalar)
            .transpose()?
            .unwrap_or_default()
            .into())
    };
    Ok([
        sound("TerroristInCarSelectVoice")?,
        sound("TerroristInCarMoveVoice")?,
        sound("TerroristInCarAttackVoice")?,
    ])
}

impl SourceAudio {
    /// Missing original samples cannot produce a sink; native capture reports
    /// that installed-data limitation separately from playable explosion FX.
    pub(crate) fn car_bomb_fire_sound_missing(&self) -> bool {
        self.events.get("CarBomberDie").is_some_and(|event| {
            !event.sounds.is_empty()
                && event
                    .sounds
                    .iter()
                    .all(|name| matches!(self.samples.get(name), Some(None)))
        })
    }

    pub(super) fn car_bomb_voice(&mut self, voice: Voice, object: usize) {
        let index = match voice {
            Voice::Select => 0,
            Voice::Move | Voice::Salvage => 1,
            Voice::Attack | Voice::AttackAir => 2,
            _ => return,
        };
        let name = self.car_bomb[index].clone();
        // Native MiscAudio is copied and receives the car ID. It does not retain
        // the per-unit binding's previous variation index.
        let _ = self.queue(&name, Some(object), None, None, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_audio::{Binding, UnitAudio, VoiceRequest};

    #[ignore = "requires original game installation"]
    #[test]
    fn installed_car_bomb_keeps_missing_original_fire_sound_and_real_positional_death_fx() {
        use bevy::prelude::Vec3;
        use generals_assets::map::MapData;
        use std::path::Path;

        let (assets, _) = crate::cleanup_verification::tests::installed();
        let map =
            MapData::parse(&assets.read("maps/whiteout/whiteout.map").unwrap().bytes).unwrap();
        let data = crate::skirmish_data::load(&assets, &map.objects).unwrap();
        let truck = data
            .types
            .iter()
            .position(|unit| unit.name == "TruckWork")
            .unwrap();
        let unit = &data.types[truck];
        let weapon = (0..unit.weapon_template_count())
            .find(|&index| {
                unit.weapon_template(index)
                    .is_some_and(|rules| rules.name == "SuicideCarBomb")
            })
            .unwrap();
        let mut audio = super::super::load(&assets, &data.types, Path::new("")).unwrap();
        assert_eq!(audio.units[truck].weapon[weapon], "CarBomberDie");
        assert_eq!(
            audio.events["CarBomberDie"].sounds,
            ["vcardiea", "vcardieb", "vcardiec"]
        );
        assert!(
            audio.events["CarBomberDie"]
                .sounds
                .iter()
                .all(|name| matches!(audio.samples.get(name), Some(None)))
        );
        for name in &audio.events["CarBomberDie"].sounds {
            for folder in ["Data/Audio/Sounds/English", "Data/Audio/Sounds"] {
                assert!(matches!(
                    assets.read(&format!("{folder}/{name}.wav")),
                    Err(generals_assets::AssetError::Missing(_))
                ));
            }
        }
        let point = Vec3::new(1275.0, 40.0, -1505.0);
        assert!(
            audio
                .queue("CarBomberDie", Some(21), Some(point), None, false)
                .is_some()
        );
        assert!(
            audio.requests.is_empty(),
            "absent original samples must not be substituted"
        );
        assert!(audio.car_bomb_fire_sound_missing());
        assert_eq!(audio.object_fx["FX_GenericCarExplode"], ["CarDie"]);
        let event = generals_sim::skirmish::object_fx::Event {
            frame: 10,
            object: 21,
            type_index: truck,
            owner: 0,
            position: [1275.0, 1505.0, 40.0],
            basis: generals_sim::skirmish::physical_ocl::transform::yaw(0.0),
            oriented_object: true,
            secondary_position: None,
            primary_geometry_radius: 0.0,
            override_radius: 0.0,
            visible_players: 1,
            clear_cells: 1,
            effect: "FX_GenericCarExplode".into(),
        };
        audio.object_fx(&event, 0);
        assert_eq!(audio.requests.len(), 1);
        let request = &audio.requests[0];
        assert_eq!(request.event, "CarDie");
        assert_eq!(request.object, None);
        assert_eq!(request.position, Some(point));
        assert!(!request.samples.is_empty());
        assert!(
            request
                .sample_names
                .iter()
                .all(|name| audio.samples.get(name).is_some_and(Option::is_some))
        );
        let available = request.samples[0].clone();
        audio.samples.insert("vcardiea".into(), Some(available));
        assert!(!audio.car_bomb_fire_sound_missing());
    }

    #[test]
    fn converted_car_keeps_vehicle_then_driver_order_and_object_identity() {
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.car_bomb = std::array::from_fn(|_| "second".into());
        audio.units.push(UnitAudio {
            name: "CarTaxiCab02".into(),
            voices: (0..19)
                .map(|_| Binding {
                    name: "first".into(),
                    previous: None,
                })
                .collect(),
            weapon: Vec::new(),
            weapon_loops: Vec::new(),
            rapid_fire: String::new(),
            wheels: std::array::from_fn(|_| String::new()),
            hacker: std::array::from_fn(|_| String::new()),
            lotus: Vec::new(),
            stealth: std::array::from_fn(|_| String::new()),
            detection_eva: std::array::from_fn(|_| String::new()),
            detectors: Vec::new(),
            capture: std::array::from_fn(|_| String::new()),
            contain: std::array::from_fn(|_| String::new()),
            strategy: None,
        });
        for voice in [Voice::Select, Voice::Move, Voice::Attack, Voice::Salvage] {
            audio.requests.clear();
            audio.voice(&VoiceRequest {
                voice,
                candidates: vec![(9, 0)],
                car_bomb: true,
            });
            assert_eq!(audio.requests.len(), 2);
            assert_eq!(audio.requests[0].event, "first");
            assert_eq!(audio.requests[1].event, "second");
            assert!(
                audio
                    .requests
                    .iter()
                    .all(|request| request.object == Some(9))
            );
        }
        for (voice, car_bomb) in [
            (Voice::Move, false),
            (Voice::Guard, true),
            (Voice::EnterHostile, true),
        ] {
            audio.requests.clear();
            audio.voice(&VoiceRequest {
                voice,
                candidates: vec![(9, 0)],
                car_bomb,
            });
            assert_eq!(audio.requests.len(), 1);
        }
        // NoSound vehicle responses still leave the original additional voice.
        audio.units[0].voices[Voice::Move.index()].name = "NoSound".into();
        audio.requests.clear();
        audio.voice(&VoiceRequest {
            voice: Voice::Move,
            candidates: vec![(9, 0)],
            car_bomb: true,
        });
        assert_eq!(audio.requests.len(), 1);
        assert_eq!(audio.requests[0].event, "second");
    }
}
