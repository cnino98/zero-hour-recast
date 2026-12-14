#[cfg(local_validation)]
use super::SourceAudio;
use super::{data, looping, random::Random};
use crate::skirmish_data::{definition, field, scalar};
use generals_assets::{content, virtual_assets::VirtualAssets};
use rodio::buffer::SamplesBuffer;
use std::{
    collections::BTreeMap,
    error::Error,
    sync::{Arc, Mutex, atomic::AtomicBool},
};

pub(super) struct State {
    pub(super) sounds: [String; 4],
}

impl State {
    pub(super) const fn new(sounds: [String; 4]) -> Self {
        Self { sounds }
    }

    pub(super) fn load(assets: &VirtualAssets) -> Result<Self, Box<dyn Error>> {
        let files = [content::scan(assets.read("data/ini/miscaudio.ini")?)?];
        let lines = &definition(&files, "MiscAudio", "")?.lines;
        let sound = |key| -> Result<String, Box<dyn Error>> {
            Ok(field(lines, 0, key)
                .map(scalar)
                .transpose()?
                .unwrap_or_default()
                .into())
        };
        Ok(Self::new([
            sound("BuildingDisabled")?,
            sound("BuildingReenabled")?,
            sound("VehicleDisabled")?,
            sound("VehicleReenabled")?,
        ]))
    }
}

pub(super) fn validate_event(event: &data::Event) -> Result<(), Box<dyn Error>> {
    // AC_ALL does not start loops: Miles only reselects bodies for AC_LOOP.
    // Finite attack/body/decay portions use the ordinary sequence decoder.
    if event.control & data::LOOP == 0 {
        return Ok(());
    }
    if event.control & !(data::LOOP | data::RANDOM | data::ALL | data::INTERRUPT) != 0
        || event.sounds.is_empty()
        || event.speech
    {
        return Err(format!(
            "{}: unrepresented native audio loop controls or portions",
            event.name
        )
        .into());
    }
    Ok(())
}

pub(super) fn validate_samples(
    event: &data::Event,
    samples: &BTreeMap<String, Option<SamplesBuffer>>,
) -> Result<(), Box<dyn Error>> {
    if event.control & data::LOOP == 0 {
        return Ok(());
    }
    for name in event.attack.iter().chain(&event.sounds).chain(&event.decay) {
        let Some(sample) = samples.get(name).and_then(Option::as_ref) else {
            // AudioFileCache::openFile fails the selected portion at playback.
            // Retain missing randomized slots; removing them changes selection.
            continue;
        };
        // The decoder converts each original recording's rate/channels lazily.
        // Missing slots remain intact; present portions must still contain PCM.
        if sample.clone().next().is_none() {
            return Err(format!("{}: loop portion has no native samples", event.name).into());
        }
    }
    Ok(())
}

pub(super) fn loop_template(
    event: &data::Event,
    samples: &BTreeMap<String, Option<SamplesBuffer>>,
    indices: [usize; 3],
    random: Arc<Mutex<Random>>,
) -> Option<looping::Template> {
    (event.control & data::LOOP != 0).then(|| looping::Template {
        attack: event
            .attack
            .get(indices[0])
            .and_then(|name| samples[name].clone()),
        decay: event
            .decay
            .get(indices[2])
            .and_then(|name| samples[name].clone()),
        bodies: event
            .sounds
            .iter()
            .map(|name| samples[name].clone())
            .collect(),
        previous: indices[1],
        randomized: event.control & data::RANDOM != 0,
        delay: event.delay,
        remaining: event.loop_count,
        pending: Arc::new(Mutex::new(None)),
        random,
        stop: Arc::new(AtomicBool::new(false)),
    })
}

#[cfg(local_validation)]
#[derive(bevy::ecs::system::SystemParam)]
pub struct HackerAudioInspection<'w, 's> {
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

#[cfg(local_validation)]
impl HackerAudioInspection<'_, '_> {
    pub fn running(&self, actor: usize, expected: &str) -> bool {
        use bevy::audio::AudioSinkPlayback;
        self.audio.object_sounds.running(actor, expected)
            && self.sinks.iter().any(|(playing, sink)| {
                playing.object == Some(actor)
                    && playing.event == expected
                    && !sink.empty()
                    && sink.position().as_secs_f64() > 0.025
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_audio/hacker/remaining_installed.rs"
    ));

    #[test]
    fn missing_loop_recordings_fail_only_when_their_native_portion_is_opened() {
        let mut audio = super::super::speech_tests::audio();
        let mut event = data::default_event();
        event.name = "original-loop".into();
        event.volume = 1.0;
        event.control = data::LOOP | data::RANDOM | data::ALL;
        event.attack = vec!["click".into()];
        event.sounds = vec!["missing-body".into()];
        event.decay = vec!["click".into()];
        audio.samples.insert("missing-body".into(), None);
        validate_event(&event).unwrap();
        validate_samples(&event, &audio.samples).unwrap();
        audio.events.insert(event.name.clone(), event);
        audio.queue("original-loop", Some(1), None, None, false);
        let request = audio.requests.pop().expect("existing attack must start");
        let template = request.looping.unwrap();
        assert_eq!(template.bodies.len(), 1);
        assert!(template.bodies[0].is_none());
        assert_eq!(template.decoder().count(), 64);
        audio
            .events
            .get_mut("original-loop")
            .unwrap()
            .attack
            .clear();
        audio.queue("original-loop", Some(1), None, None, false);
        assert!(
            audio.requests.is_empty(),
            "missing initial body cannot start"
        );
    }
}
