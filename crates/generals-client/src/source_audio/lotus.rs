//! Authored finite hack and stealth callbacks; native loop handles end with preparation.
use super::{Match, SourceAudio};
use crate::{
    playtest_view,
    skirmish_data::{blocks, field, scalar},
};
use generals_assets::content::ContentLine;
use generals_sim::skirmish::{UnitType, stealth};
use std::error::Error;

#[cfg(any(test, local_validation))]
#[derive(bevy::ecs::system::SystemParam)]
pub struct Inspection<'w, 's> {
    audio: bevy::prelude::Res<'w, SourceAudio>,
    sinks: bevy::prelude::Query<
        'w,
        's,
        (
            &'static super::playback::Playing,
            &'static bevy::prelude::AudioSink,
        ),
    >,
}

#[cfg(any(test, local_validation))]
impl Inspection<'_, '_> {
    pub fn sample(self, actor: usize, unit: usize, ability: usize) -> ([bool; 5], bool) {
        use bevy::audio::AudioSinkPlayback;
        let voice = [
            super::Voice::LotusCaptureMode,
            super::Voice::LotusVehicleMode,
            super::Voice::LotusCashMode,
        ][ability];
        let mode = &self.audio.units[unit].voices[voice.index()].name;
        let binding = &self.audio.units[unit].lotus[ability];
        let sounds = [
            (None, mode),
            (Some(actor), &binding[0]),
            (Some(actor), &binding[4]),
            (Some(actor), &binding[5]),
            (Some(actor), &binding[3]),
        ];
        let heard = sounds.map(|(object, name)| {
            self.sinks.iter().any(|(playing, sink)| {
                playing.object == object
                    && playing.event == *name
                    && sink.position().as_secs_f64() > 0.01
            })
        });
        let finished = !self.sinks.iter().any(|(playing, sink)| {
            playing.object.is_none() && playing.event == *mode && !sink.empty()
        });
        (heard, finished)
    }
}

pub(super) fn stealth_bindings(lines: &[ContentLine]) -> Result<[String; 2], Box<dyn Error>> {
    let name = |key| -> Result<String, Box<dyn Error>> {
        Ok(field(lines, 0, key)
            .map(scalar)
            .transpose()?
            .unwrap_or_default()
            .into())
    };
    Ok([name("SoundStealthOn")?, name("SoundStealthOff")?])
}

pub(super) fn detection_bindings(lines: &[ContentLine]) -> Result<[String; 2], Box<dyn Error>> {
    let modules = blocks(lines, 0, "Behavior")?;
    let module = modules.iter().find(|module| {
        module[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "StealthUpdate")
    });
    ["EnemyDetectionEvaEvent", "OwnDetectionEvaEvent"]
        .map(|key| {
            let name = module
                .and_then(|module| field(module, 1, key))
                .map(scalar)
                .transpose()?
                .unwrap_or_default();
            if !name.is_empty() && name != "Invalid" && !super::sabotage::supports_eva(name) {
                return Err(format!("unsupported stealth detection EVA event {name}").into());
            }
            Ok(if name == "Invalid" {
                String::new()
            } else {
                name.into()
            })
        })
        .into_iter()
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?
        .try_into()
        .map_err(|_| "stealth detection EVA pair".into())
}

pub(super) fn detector_bindings(unit: &UnitType) -> Vec<[String; 2]> {
    unit.behavior
        .detectors
        .iter()
        .map(|rules| {
            rules.feedback.as_ref().map_or_else(
                || [String::new(), String::new()],
                |feedback| feedback.sounds.clone(),
            )
        })
        .collect()
}

pub(super) fn bindings(
    unit: &UnitType,
    lines: &[ContentLine],
) -> Result<Vec<[String; 6]>, Box<dyn Error>> {
    if !unit.behavior.special_abilities.iter().any(|rules| rules.power.as_ref().is_some_and(|power| power.kind == generals_sim::skirmish::special_ability::PowerType::SpecialBlacklotusCaptureBuilding)) {
        return Ok(Vec::new());
    }
    let modules = blocks(lines, 0, "Behavior")?;
    let sounds = blocks(lines, 0, "UnitSpecificSounds")?;
    let mut result = Vec::new();
    for (power, complete) in [
        (
            "SpecialAbilityBlackLotusCaptureBuilding",
            "VoiceCaptureBuildingComplete",
        ),
        (
            "SpecialAbilityBlackLotusDisableVehicleHack",
            "VoiceDisableVehicleComplete",
        ),
        (
            "SpecialAbilityBlackLotusStealCashHack",
            "VoiceStealCashComplete",
        ),
    ] {
        let mut names = std::array::from_fn(|_| String::new());
        for module in &modules {
            if field(module, 1, "SpecialPowerTemplate")
                .map(scalar)
                .transpose()?
                != Some(power)
            {
                continue;
            }
            for (index, key) in [
                (0, "InitiateSound"),
                (1, "UnpackSound"),
                (2, "PackSound"),
                (4, "PrepSoundLoop"),
                (5, "TriggerSound"),
            ] {
                if let Some(line) = field(module, 1, key) {
                    names[index] = scalar(line)?.into();
                }
            }
        }
        for module in &sounds {
            if let Some(line) = field(module, 1, complete) {
                names[3] = scalar(line)?.into();
            }
        }
        result.push(names);
    }
    Ok(result)
}

impl SourceAudio {
    pub(super) fn update_stealth_audio(&mut self, battle: &Match) {
        let game = &battle.simulation;
        if self.capture.stealth_frame == Some(game.tick) {
            return;
        }
        self.capture.stealth_frame = Some(game.tick);
        for event in &game.presentation.stealth_events {
            if let stealth::Event::Scan {
                detector,
                module,
                found,
                feedback: Some(scan),
            } = event
                && game.presentation_visible(scan.visible_players, battle.viewed_player())
            {
                let name =
                    self.units[scan.type_index].detectors[*module][usize::from(*found)].clone();
                let [x, y, z] = scan.position;
                let clear = matches!(
                    game.visibility_cell(battle.viewed_player(), [x, y]),
                    generals_sim::skirmish::visibility::Status::Clear
                );
                self.queue_visible(
                    &name,
                    Some(*detector),
                    bevy::prelude::Vec3::new(x, z, -y),
                    clear,
                );
            }
            let stealth::Event::Sound { object, on } = *event else {
                continue;
            };
            let actor = &game.entities[object];
            let name = self.units[actor.type_index].stealth[usize::from(!on)].clone();
            let point = playtest_view::unit_position(game, object) * 10.0;
            let clear = matches!(
                game.visibility_cell(battle.viewed_player(), [point.x, -point.z]),
                generals_sim::skirmish::visibility::Status::Clear
            );
            self.queue_visible(&name, Some(object), point, clear);
        }
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_audio/lotus/tests.rs"
    ));
}

#[cfg(test)]
mod detection_tests {
    use super::detection_bindings;
    use generals_assets::{content, virtual_assets::Asset};

    #[test]
    fn hero_detection_retains_distinct_enemy_and_own_eva_names_and_rejects_unmapped_events() {
        let file = content::scan(Asset { path: "hero.ini".into(), origin: "native StealthUpdate fields".into(),
            bytes: b"Object Hero\nBehavior=StealthUpdate Cloak\nEnemyDetectionEvaEvent=EnemyBlackLotusDetected\nOwnDetectionEvaEvent=OwnBlackLotusDetected\nEnd\nEnd\n".to_vec() }).unwrap();
        assert_eq!(
            detection_bindings(&file.declarations[0].lines).unwrap(),
            ["EnemyBlackLotusDetected", "OwnBlackLotusDetected"]
        );
        let invalid = content::scan(Asset { path: "hero.ini".into(), origin: "unsupported authored EVA".into(),
            bytes: b"Object Hero\nBehavior=StealthUpdate Cloak\nOwnDetectionEvaEvent=UnmappedHeroWarning\nEnd\nEnd\n".to_vec() }).unwrap();
        assert!(detection_bindings(&invalid.declarations[0].lines).is_err());
    }
}
