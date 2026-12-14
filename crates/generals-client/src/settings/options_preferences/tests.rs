use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);

fn options_fixture(
    name: &str,
    game_data: &str,
) -> (std::path::PathBuf, VirtualAssets, std::path::PathBuf) {
    use generals_assets::virtual_assets::Layer;

    let directory = std::env::temp_dir()
        .join("generals-client-tests")
        .join(format!(
            "options-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(directory.join("data/ini")).unwrap();
    fs::create_dir_all(directory.join("UserData")).unwrap();
    fs::write(
        directory.join("data/ini/audiosettings.ini"),
        "AudioSettings\n DefaultMusicVolume = 50%\n DefaultSoundVolume = 50%\n Default3DSoundVolume = 50%\n DefaultSpeechVolume = 50%\n Relative2DVolume = 0%\nEnd\n",
    )
    .unwrap();
    fs::write(directory.join("data/ini/gamedata.ini"), game_data).unwrap();
    let assets = VirtualAssets::from_layers(vec![Layer::Loose(directory.clone())]);
    let original = directory.join("UserData/Options.ini");
    (directory, assets, original)
}

#[test]
fn selected_preset_controls_shadows_and_custom_uses_the_players_options() {
    let (directory, assets, original) =
        options_fixture("shadows", "GameData\n UseShadowDecals = No\nEnd\n");
    fs::write(directory.join("data/ini/gamelod.ini"),
        "StaticGameLOD Low\n UseShadowDecals = No\nEnd\nStaticGameLOD High\n UseShadowDecals = Yes\nEnd\n").unwrap();
    let presets = crate::settings::graphics_settings::Presets::load(&assets).unwrap();
    for (settings, visible) in [
        ("StaticGameLOD = High\nUseShadowDecals = no\n", true),
        ("StaticGameLOD = Low\nUseShadowDecals = yes\n", false),
        ("StaticGameLOD = Custom\nUseShadowDecals = yes\n", true),
        ("StaticGameLOD = Custom\n", false),
    ] {
        fs::write(&original, settings).unwrap();
        let preferences = Preferences::load(&assets, &original).unwrap();
        assert_eq!(presets.current(&preferences, None).switches[1], visible);
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn observer_preference_defaults_to_yes_and_survives_other_options_saving() {
    let (directory, assets, original) = options_fixture("observer", "GameData\nEnd\n");
    for (source, enabled) in [
        ("", true),
        ("PlayerObserverEnabled = yes\n", true),
        ("PlayerObserverEnabled = YeS\n", true),
        ("PlayerObserverEnabled = no\n", false),
        ("PlayerObserverEnabled = true\n", false),
        ("PlayerObserverEnabled = unknown\n", false),
    ] {
        fs::write(&original, source).unwrap();
        let mut preferences = Preferences::load(&assets, &original).unwrap();
        assert_eq!(preferences.player_observer_enabled(), enabled);
        let mut draft = preferences.draft();
        draft.gamma = 75;
        preferences.save(&draft).unwrap();
        assert_eq!(preferences.player_observer_enabled(), enabled);
        assert_eq!(
            Preferences::load(&assets, &original)
                .unwrap()
                .player_observer_enabled(),
            enabled
        );
        assert_eq!(fs::read_to_string(&original).unwrap(), source);
        fs::remove_file(&preferences.path).unwrap();
    }
    fs::remove_dir_all(directory).unwrap();
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/options_preferences/tests/installed_items.rs"
));

#[test]
fn original_scroll_factor_uses_integer_prefix_and_minimum_one() {
    for (input, expected) in [
        ("0", 0.01_f32),
        ("-12", 0.01),
        ("50.9", 0.5),
        ("  +145tail", 1.45),
        ("garbage", 0.01),
        ("300", 3.0),
    ] {
        let fields = fields(&format!("ScrollFactor = {input}"));
        assert_eq!(scroll(&fields, 0.5).unwrap().to_bits(), expected.to_bits());
    }
    assert_eq!(
        scroll(&BTreeMap::new(), 0.5).unwrap().to_bits(),
        0.5_f32.to_bits()
    );
}

#[test]
fn source_resolution_parsing_keeps_custom_dimensions_and_rejects_invalid_windows() {
    for (text, expected) in [
        ("1920 1200", Some([1920, 1200])),
        ("+1217 +763 trailing", Some([1217, 763])),
        ("1920", None),
        ("1920.0 1080", None),
        ("garbage", None),
        ("0 600", None),
        ("-800 600", None),
        ("2147483648 600", None),
    ] {
        assert_eq!(resolution(Some(text)), expected);
    }
    assert_eq!(resolution(None), None);
    assert_eq!(integer_prefix("+73.8tail"), 73);
    assert_eq!(integer_prefix("garbage"), 0);
}

#[test]
fn source_display_defaults_honor_authored_game_data_dimensions() {
    let lines = [
        content::ContentLine {
            line: 1,
            tokens: vec!["XResolution".into(), "1600".into()],
            raw: "XResolution = 1600".into(),
            assigned: true,
            depth: Some(0),
        },
        content::ContentLine {
            line: 2,
            tokens: vec!["YResolution".into(), "900".into()],
            raw: "YResolution = 900".into(),
            assigned: true,
            depth: Some(0),
        },
    ];
    assert_eq!(display_defaults(&[]).unwrap(), [800, 600]);
    assert_eq!(display_defaults(&lines[..1]).unwrap(), [1600, 600]);
    assert_eq!(display_defaults(&lines).unwrap(), [1600, 900]);
    let invalid = [content::ContentLine {
        line: 1,
        tokens: vec!["XResolution".into(), "0".into()],
        raw: "XResolution = 0".into(),
        assigned: true,
        depth: Some(0),
    }];
    assert!(display_defaults(&invalid).is_err());
}

#[test]
fn texture_filter_preferences_use_native_names_integer_prefix_and_preserve_original() {
    use crate::source_texture::filtering::Settings;
    let (directory, assets, original) = options_fixture("filter", "GameData\nEnd\n");
    for (source, mode, anisotropy) in [
        ("", None, 2),
        ("TextureFilter = TrILiNeAr\n", Some("Trilinear"), 2),
        (
            "TextureFilter = Anisotropic\nAnisotropyLevel = 7extra\n",
            Some("Anisotropic"),
            7,
        ),
        (
            "TextureFilter = invalid\nAnisotropyLevel = -3\n",
            Some("None"),
            2,
        ),
    ] {
        fs::write(&original, source).unwrap();
        let mut preferences = Preferences::load(&assets, &original).unwrap();
        assert!(preferences.texture_filter() == Settings::parse(mode, anisotropy));
        preferences.save(&preferences.draft()).unwrap();
        let restored = Preferences::load(&assets, &original).unwrap();
        assert!(restored.texture_filter() == preferences.texture_filter());
        assert_eq!(fs::read_to_string(&original).unwrap(), source);
        fs::remove_file(&preferences.path).unwrap();
    }
    fs::remove_dir_all(directory).unwrap();
}
