use super::*;

fn audio(looping: bool, enabled: bool) -> SourceAudio {
    let mut audio = super::super::speech_tests::audio();
    let event = audio.events.get_mut("click").unwrap();
    event.world = true;
    event.max_range = 100.0;
    event.control = if looping { data::LOOP } else { 0 };
    event.restrictions = data::ST_SHROUDED;
    audio.map_ambient.bindings.push(Binding {
        sounds: ["click".into(), String::new(), String::new(), String::new()],
        custom: None,
        enabled,
        initial_enabled: enabled,
        category: None,
        object: Some(0),
        owner: Some(0),
        playing: None,
    });
    audio
}

#[test]
fn placed_one_shot_plays_once_damage_falls_back_and_disabled_reset_is_retained() {
    let mut audio = audio(false, true);
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert_eq!(audio.requests.len(), 1);
    let first = audio.requests[0].handle.clone().unwrap();
    audio.requests.clear();
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert!(audio.requests.is_empty());
    audio.map_ambient_sound(0, 1, Vec3::ZERO, true, 0);
    assert!(audio.map_ambient.stopped(Some(&first)));
    assert_eq!(audio.requests[0].event, "click");
    audio.stop_map_ambient(0);
    audio.requests.clear();
    audio.map_ambient_sound(0, 1, Vec3::ZERO, true, 0);
    assert!(audio.requests.is_empty());
    audio.map_ambient.reset();
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert_eq!(audio.requests.len(), 1);
    audio.requests.clear();
    // Rubble never falls back to a pristine living sound.
    audio.map_ambient_sound(0, 3, Vec3::ZERO, true, 0);
    assert!(audio.requests.is_empty());
}

#[test]
fn permanent_ambient_retries_after_fog_and_distance_and_stops_exact_loop() {
    let mut audio = audio(true, true);
    audio.map_ambient_sound(0, 0, Vec3::splat(100.0), true, 0);
    assert!(audio.requests.is_empty());
    audio.map_ambient_sound(0, 0, Vec3::ZERO, false, 0);
    assert!(audio.requests.is_empty());
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert_eq!(audio.requests.len(), 1);
    let stop = audio.requests[0].looping.as_ref().unwrap().stop.clone();
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert_eq!(audio.requests.len(), 1);
    audio.stop_map_ambient(0);
    assert!(stop.load(Ordering::Acquire));
    audio.requests.clear();
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert!(audio.requests.is_empty());
    audio.map_ambient.reset();
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert_eq!(audio.requests.len(), 1);
}

#[test]
fn shrouded_rejection_follows_play_info_rng_but_audience_precedes_it() {
    let mut audio = audio(true, true);
    audio.events.get_mut("click").unwrap().volume_shift = -0.2;
    audio.map_ambient_sound(0, 0, Vec3::ZERO, false, 0);
    assert!(audio.requests.is_empty());
    let mut expected = super::super::random::Random::new(74);
    let _ = expected.real(0.8, 1.0);
    assert_eq!(
        audio.random.lock().unwrap().real(0.0, 1.0).to_bits(),
        expected.real(0.0, 1.0).to_bits()
    );
    audio.events.get_mut("click").unwrap().restrictions = data::ST_PLAYER | data::ST_REQUIRES_OWNER;
    audio.map_ambient.bindings[0].owner = Some(1);
    audio.map_ambient_sound(0, 0, Vec3::ZERO, true, 0);
    assert!(audio.requests.is_empty());
    assert_eq!(
        audio.random.lock().unwrap().real(0.0, 1.0).to_bits(),
        expected.real(0.0, 1.0).to_bits()
    );
}

#[test]
fn customized_volume_is_a_fraction_ranges_are_native_and_nonloop_count_is_ignored() {
    let mut placement = Placement {
        object: generals_sim::skirmish::MapWorldPlacement::Object(0),
        sounds: std::array::from_fn(|_| String::new()),
        name: None,
        enabled: None,
        customized: true,
        looping: Some(false),
        loop_count: Some(-1),
        min_volume: None,
        volume: Some(0.9),
        min_range: Some(230.0),
        max_range: None,
        priority: Some(3),
    };
    let mut event = data::default_event();
    event.control = data::LOOP;
    assert!(customize(&mut event, &placement).unwrap());
    assert_eq!(event.control & data::LOOP, 0);
    assert_eq!(event.volume.to_bits(), 0.9_f32.to_bits());
    assert_eq!(event.min_range.to_bits(), 230.0_f32.to_bits());
    assert_eq!(event.priority, 3);
    assert!(!permanent(&event));
    placement.looping = Some(true);
    placement.loop_count = Some(1);
    assert!(
        custom_event(&event, &placement, 0)
            .err()
            .unwrap()
            .to_string()
            .contains("objectSoundAmbientLoopCount")
    );
}

#[test]
fn native_inert_min_volume_override_changes_event_identity_without_a_volume_floor() {
    let mut audio = audio(true, true);
    audio.events.get_mut("click").unwrap().volume = 0.3;
    let placement = Placement {
        object: generals_sim::skirmish::MapWorldPlacement::Object(0),
        sounds: ["click".into(), String::new(), String::new(), String::new()],
        name: None,
        enabled: None,
        customized: true,
        looping: None,
        loop_count: None,
        min_volume: Some(0.9),
        volume: None,
        min_range: None,
        max_range: None,
        priority: None,
    };
    let first = custom_event(&audio.events["click"], &placement, 4)
        .unwrap()
        .unwrap();
    let second = custom_event(&audio.events["click"], &placement, 5)
        .unwrap()
        .unwrap();
    assert_eq!(first.name, " CUSTOM 4 click");
    assert_eq!(second.name, " CUSTOM 5 click");
    assert_eq!(first.volume.to_bits(), 0.3_f32.to_bits());
    assert_eq!(
        audio
            .volume(&first, first.volume, Some(Vec3::ZERO))
            .to_bits(),
        (0.3_f32 * audio.settings.world_volume).to_bits()
    );
}

#[ignore = "requires original game installation"]
#[test]
fn original_seaside_trawler_override_resolves_a_unique_real_audio_event() {
    let root = generals_assets::game_root().unwrap();
    let game = crate::playtest::map_fixture::Fixture::load(
        &root,
        "maps/seaside mutiny/seaside mutiny.map",
    )
    .unwrap()
    .into_simulation()
    .unwrap();
    let assets = VirtualAssets::for_zero_hour(
        root.join("GameData/Command and Conquer Generals"),
        root.join("GameData/Command and Conquer Generals Zero Hour"),
    )
    .unwrap();
    let mut audio = super::super::load(&assets, &game.catalog, std::path::Path::new("")).unwrap();
    audio.load_map_ambient(&assets, &game).unwrap();
    let overrides: Vec<_> = game
        .map_ambient()
        .iter()
        .enumerate()
        .filter(|(_, item)| item.name.as_deref() == Some("Amb_UrbanDocksBouy"))
        .collect();
    assert_eq!(overrides.len(), 1);
    let (ordinal, placement) = overrides[0];
    let (id, _, _, _) = game.map_ambient_object(&placement.object).unwrap();
    let id = id.expect("actual source-created trawler Object");
    assert_eq!(
        game.catalog[game.entities[id].type_index].name,
        "BoatFishingTrowler"
    );
    let name = audio.map_ambient.bindings[ordinal].custom.as_ref().unwrap();
    assert_eq!(name, &format!(" CUSTOM {ordinal} Amb_UrbanDocksBouy"));
    let event = &audio.events[name];
    assert!(permanent(event));
    assert!(!event.sounds.is_empty());
    assert!(
        event
            .sounds
            .iter()
            .all(|sample| audio.samples[sample].is_some())
    );
}
