use super::{SourceAudio, data, music::Music, play_info, random::Random};
use bevy::prelude::Vec3;
use std::collections::BTreeMap;

pub(super) fn audio() -> SourceAudio {
    let mut events = BTreeMap::new();
    let mut samples = BTreeMap::new();
    for (name, speech) in [("first", true), ("second", true), ("click", false)] {
        let mut event = data::default_event();
        event.name = name.into();
        event.speech = speech;
        event.volume = 1.0;
        event.sounds = vec![name.into()];
        events.insert(name.into(), event);
        samples.insert(
            name.into(),
            Some(rodio::buffer::SamplesBuffer::new(
                std::num::NonZeroU16::new(1).expect("one channel"),
                std::num::NonZeroU32::new(22_050).expect("source sample rate"),
                vec![0.1; 32],
            )),
        );
    }
    SourceAudio {
        eva_enabled: true,
        speech_disallowed: false,
        events,
        samples,
        units: Vec::new(),
        volumes: super::volumes::Volumes::new(1.0, 0.2, 0.3, 0.7),
        settings: data::Settings {
            speech_volume: 0.7,
            streaming_folder: "Speech".into(),
            sound_volume: 0.2,
            world_volume: 0.3,
            sample_counts: [4, 25],
            minimum_volume: 0.02,
            global_range: [0.0, 10000.0],
            fade: true,
            exponent: 4.0,
            microphone_height: 0.0,
            microphone_fraction: 0.0,
            zoom: [0.0; 3],
            root: "Data/Audio".into(),
            folder: "Sounds".into(),
            extension: "wav".into(),
        },
        random: std::sync::Arc::new(std::sync::Mutex::new(Random::new(74))),
        firing: super::firing::State::new(),
        wheels: super::wheels::State::new(),
        hazards: super::hazards::State::new(),
        fires: super::fire::State::new(),
        aircraft: super::aircraft::State::new(),
        map_ambient: super::map_ambient::State::new(),
        capture: super::capture::State::new([String::new(), String::new()]),
        radar: super::radar::State::new([String::new(), String::new()]),
        sabotage: super::sabotage::State::fixture(),
        salvage: [String::new(), String::new(), String::new()],
        car_bomb: [String::new(), String::new(), String::new()],
        pilot: String::new(),
        object_fx: BTreeMap::new(),
        object_sounds: super::object_sounds::State::new(),
        move_sounds: super::lifecycle::State::new(),
        research: Vec::new(),
        requests: Vec::new(),
        volume_changes: Vec::new(),
        listener: Vec3::ZERO,
        listener_right: Vec3::X,
        zoom_volume: 1.0,
        generation: 0,
        serial: 0,
        music: Music::test_fixture(),
    }
}

#[test]
fn positional_sound_uses_final_cell_after_rng_with_global_critical_and_2d_exceptions() {
    let mut hidden = audio();
    let mut clear = audio();
    for audio in [&mut hidden, &mut clear] {
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.restrictions = data::ST_SHROUDED;
        event.pitch = [0.8, 1.2];
    }
    hidden.fx("click", [10.0, 20.0, 30.0], false);
    clear.fx("click", [10.0, 20.0, 30.0], true);
    assert!(hidden.requests.is_empty());
    assert_eq!(
        clear.requests[0].position,
        Some(Vec3::new(10.0, 30.0, -20.0))
    );
    assert_eq!(
        hidden.random.lock().unwrap().index(10_000),
        clear.random.lock().unwrap().index(10_000)
    );
    hidden.events.get_mut("click").unwrap().priority = 4;
    hidden.fx("click", [10.0, 20.0, 30.0], false);
    hidden.events.get_mut("click").unwrap().priority = 0;
    hidden.events.get_mut("click").unwrap().restrictions |= data::ST_GLOBAL;
    hidden.fx("click", [10.0, 20.0, 30.0], false);
    hidden.events.get_mut("click").unwrap().restrictions = data::ST_SHROUDED;
    hidden.events.get_mut("click").unwrap().world = false;
    hidden.fx("click", [10.0, 20.0, 30.0], false);
    assert_eq!(hidden.requests.len(), 3);
}

#[test]
fn missing_later_finite_portion_keeps_attack_and_does_not_skip_to_decay() {
    let mut audio = audio();
    let event = audio.events.get_mut("click").unwrap();
    event.attack = vec!["first".into()];
    event.sounds = vec!["missing-body".into()];
    event.decay = vec!["second".into()];
    audio.samples.insert("missing-body".into(), None);
    audio.ui("click");
    assert_eq!(audio.requests.len(), 1);
    let samples = &audio.requests[0].samples;
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].clone().collect::<Vec<_>>(), [0.1; 32]);
}

#[test]
fn missing_attack_still_consumes_original_decay_variant_draw() {
    let mut present = audio();
    let mut missing = audio();
    for audio in [&mut present, &mut missing] {
        let event = audio.events.get_mut("click").unwrap();
        event.attack = vec!["attack-a".into(), "attack-b".into()];
        event.decay = vec!["decay-a".into(), "decay-b".into(), "decay-c".into()];
        event.pitch = [0.8, 1.2];
        let sample = audio.samples["click"].clone();
        for name in ["attack-a", "attack-b", "decay-a", "decay-b", "decay-c"] {
            audio.samples.insert(name.into(), sample.clone());
        }
    }
    missing.samples.insert("attack-a".into(), None);
    missing.samples.insert("attack-b".into(), None);
    present.ui("click");
    missing.ui("click");
    assert_eq!(present.requests.len(), 1);
    assert!(missing.requests.is_empty());
    assert_eq!(
        present.random.lock().unwrap().index(10_000),
        missing.random.lock().unwrap().index(10_000)
    );
}

#[test]
fn protected_speech_rejects_new_requests_before_random_and_keeps_effects_enabled() {
    let mut audio = audio();
    audio.speech_disallowed = true;
    audio.events.get_mut("first").expect("speech").pitch = [0.8, 1.2];
    audio.speech("first", false);
    audio.speech("first", true);
    assert!(audio.requests.is_empty());
    assert_eq!(
        audio.random.lock().unwrap().index(10_000),
        Random::new(74).index(10_000)
    );
    audio.ui("click");
    assert_eq!(audio.requests.len(), 1);
    assert_eq!(audio.requests[0].event, "click");
    assert_eq!(
        audio.volume(&audio.events["first"], 1.0, None).to_bits(),
        0.7_f32.to_bits()
    );
    assert_eq!(
        audio.volume(&audio.events["click"], 1.0, None).to_bits(),
        0.2_f32.to_bits()
    );
}

#[test]
fn speech_uses_literal_file_and_source_rate_but_preserves_audio_random_draws() {
    let mut event = data::default_event();
    event.speech = true;
    event.sounds = vec!["original.wav".into()];
    event.delay = [10.0, 250.0];
    event.pitch = [0.8, 1.2];
    event.volume = 0.7;
    event.volume_shift = -0.2;
    let mut actual = Random::new(74);
    let mut expected = Random::new(74);
    expected.real(0.8, 1.2);
    let expected_volume = 0.7 * expected.real(0.8, 1.0);
    let (file, delay, pitch, volume_shift) = play_info(&event, &mut actual, Some(7));
    assert_eq!(file, 0);
    assert_eq!(delay.to_bits(), 0.0_f32.to_bits());
    assert_eq!(pitch.to_bits(), 1.0_f32.to_bits());
    assert_eq!(
        (event.volume * volume_shift).to_bits(),
        expected_volume.to_bits()
    );
    assert_eq!(actual.index(10_000), expected.index(10_000));
}
