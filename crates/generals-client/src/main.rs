#[cfg(any(test, local_validation))]
mod aircraft_capture;
#[cfg(local_validation)]
mod aircraft_crash_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/aircraft_crash_capture.rs"
    ));
}
mod aircraft_pose;
#[cfg(any(test, local_validation))]
mod aircraft_verification;
#[cfg(local_validation)]
mod all_ai_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/all_ai_verification.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod angry_mob_capture;
#[cfg(any(test, local_validation))]
mod angry_mob_verification;
#[cfg(local_validation)]
mod artillery_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/artillery_capture.rs"
    ));
}
#[cfg(local_validation)]
mod artillery_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/artillery_verification.rs"
    ));
}
mod attack_cursor;
#[cfg(local_validation)]
mod aurora_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/aurora_capture.rs"
    ));
}
#[cfg(local_validation)]
mod aurora_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/aurora_verification.rs"
    ));
}
#[cfg(local_validation)]
mod battle_bus_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/battle_bus_capture.rs"
    ));
}
#[cfg(local_validation)]
mod battle_bus_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/battle_bus_verification.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod capture_framing;
#[cfg(local_validation)]
mod capture_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/capture_verification.rs"
    ));
}
#[cfg(local_validation)]
mod car_bomb_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/car_bomb_capture.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod china_aircraft_capture;
#[cfg(any(test, local_validation))]
mod china_aircraft_verification;
#[cfg(local_validation)]
mod china_power_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/china_power_verification.rs"
    ));
}
#[cfg(local_validation)]
mod cleanup_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/cleanup_verification.rs"
    ));
}
mod container_data;
mod content_overlay;
mod control_bar;
#[cfg(local_validation)]
mod crawler_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/crawler_verification.rs"
    ));
}
#[cfg(local_validation)]
mod defense_performance {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/defense_performance.rs"
    ));
}
#[cfg(local_validation)]
mod demo_trap_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/demo_trap_capture.rs"
    ));
}
#[cfg(local_validation)]
mod demo_trap_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/demo_trap_verification.rs"
    ));
}
mod diagnostics;
#[cfg(local_validation)]
mod disarm_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/disarm_capture.rs"
    ));
}
#[cfg(local_validation)]
mod disarm_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/disarm_verification.rs"
    ));
}
#[cfg(local_validation)]
mod drone_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/drone_capture.rs"
    ));
}
#[cfg(local_validation)]
mod drone_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/drone_verification.rs"
    ));
}
mod display_gamma;
mod dynamic_lod;
#[cfg(any(test, local_validation))]
mod ecm_capture;
#[cfg(any(test, local_validation))]
mod ecm_verification;
#[cfg(local_validation)]
mod fake_building_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/fake_building_capture.rs"
    ));
}
#[cfg(local_validation)]
mod fake_building_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/fake_building_verification.rs"
    ));
}
#[cfg(local_validation)]
mod feedback_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/feedback_verification.rs"
    ));
}
#[cfg(local_validation)]
mod fire_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/fire_capture.rs"
    ));
}
#[cfg(local_validation)]
mod fire_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/fire_verification.rs"
    ));
}
#[cfg(local_validation)]
mod firebase_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/firebase_capture.rs"
    ));
}
#[cfg(local_validation)]
mod firebase_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/firebase_verification.rs"
    ));
}
mod fonts;
mod frame_stats;
#[cfg(local_validation)]
mod general_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/general_verification.rs"
    ));
}
#[cfg(test)]
#[cfg(local_validation)]
mod gla_power_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/gla_power_verification.rs"
    ));
}
#[cfg(local_validation)]
mod ground_integration_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/ground_integration_verification.rs"
    ));
}
#[cfg(local_validation)]
mod hacker_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/hacker_verification.rs"
    ));
}
#[cfg(local_validation)]
mod helix_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/helix_capture.rs"
    ));
}
#[cfg(local_validation)]
mod helix_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/helix_verification.rs"
    ));
}
#[cfg(local_validation)]
mod hijacker_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/hijacker_capture.rs"
    ));
}
mod hijacker_feedback;
#[cfg(local_validation)]
mod hijacker_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/hijacker_verification.rs"
    ));
}
mod horde_decal;
#[cfg(local_validation)]
mod horde_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/horde_verification.rs"
    ));
}
mod income;
#[cfg(local_validation)]
mod income_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/income_verification.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod infantry_verification;
#[cfg(any(test, local_validation))]
mod infiltrator_capture;
#[cfg(any(test, local_validation))]
mod infiltrator_verification;
mod input;
#[cfg(any(test, local_validation))]
mod jarmen_capture;
#[cfg(any(test, local_validation))]
mod jarmen_verification;
mod laser_beam;
mod light_environment;
mod light_pulse;
#[cfg(local_validation)]
mod lightpulse_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/lightpulse_capture.rs"
    ));
}
mod lockon_cursor;
#[cfg(local_validation)]
mod maintenance_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/maintenance_verification.rs"
    ));
}
mod map_scripts;
mod map_selection;
#[cfg(any(test, local_validation))]
mod microwave_capture;
#[cfg(any(test, local_validation))]
mod microwave_verification;
mod model_animation;
mod model_render;
mod model_shadow_volume;
mod model_shadows;
mod model_upload;
mod move_hint;
mod occlusion;
mod shell_scripts;
#[cfg(local_validation)]
mod neutral_expanded_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/neutral_expanded_capture.rs"
    ));
}
#[cfg(local_validation)]
mod neutral_expanded_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/neutral_expanded_verification.rs"
    ));
}
#[cfg(local_validation)]
mod neutral_tech_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/neutral_tech_capture.rs"
    ));
}
#[cfg(local_validation)]
mod neutral_tech_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/neutral_tech_verification.rs"
    ));
}
mod notifications;
#[cfg(local_validation)]
mod observer_memory_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/observer_memory_capture.rs"
    ));
}
mod opponent_data;
#[cfg(any(test, local_validation))]
mod opponent_verification;
mod options_preferences;
#[cfg(local_validation)]
mod outpost_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/outpost_capture.rs"
    ));
}
#[cfg(local_validation)]
mod outpost_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/outpost_verification.rs"
    ));
}
#[cfg(local_validation)]
mod ground_ability_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/ground_ability_capture.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod air_support_capture;
#[cfg(local_validation)]
mod superweapon_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/superweapon_capture.rs"
    ));
}
#[cfg(local_validation)]
mod china_power_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/china_power_capture.rs"
    ));
}
#[cfg(local_validation)]
mod gla_power_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/gla_power_capture.rs"
    ));
}
#[cfg(local_validation)]
mod recon_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/recon_capture.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod world_interaction_capture;
#[cfg(local_validation)]
mod paladin_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/paladin_capture.rs"
    ));
}
mod particle_uplink;
mod particles;
mod physical_debris;
#[cfg(local_validation)]
mod placement_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/placement_verification.rs"
    ));
}
mod persistence;
mod playtest;
mod playtest_ui;
mod playtest_view;
#[cfg(local_validation)]
mod point_defense_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/point_defense_capture.rs"
    ));
}
#[cfg(local_validation)]
mod point_defense_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/point_defense_verification.rs"
    ));
}
#[cfg(local_validation)]
mod production_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/production_verification.rs"
    ));
}
mod progression_data;
#[cfg(local_validation)]
mod progression_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/progression_verification.rs"
    ));
}
mod projectile_data;
mod projectile_render;
mod projectile_stream;
#[cfg(local_validation)]
mod projectile_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/projectile_verification.rs"
    ));
}
mod radar;
mod radius_cursor;
#[cfg(local_validation)]
mod reinforcement_pad_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/reinforcement_pad_capture.rs"
    ));
}
mod render_performance;
#[cfg(local_validation)]
mod research_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/research_capture.rs"
    ));
}
#[cfg(local_validation)]
mod results_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/results_verification.rs"
    ));
}
mod road_view;
mod sabotage_feedback;
#[cfg(local_validation)]
mod sabotage_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/sabotage_verification.rs"
    ));
}
mod graphics_settings;
mod scenery_clear;
mod scorch;
mod selection_feedback;
#[cfg(any(test, local_validation))]
mod sentry_capture;
#[cfg(any(test, local_validation))]
mod sentry_verification;
mod shell_presentation;
mod skirmish_data;
mod skirmish_preferences;
mod skirmish_records;
#[cfg(any(test, local_validation))]
mod skirmish_verification;
mod sorted_view;
mod source_audio;
mod source_material;
mod source_texture;
mod source_ui;
#[cfg(local_validation)]
mod speaker_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/speaker_capture.rs"
    ));
}
#[cfg(local_validation)]
mod speaker_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/speaker_verification.rs"
    ));
}
mod spectre_decals;
#[cfg(local_validation)]
mod stealth_fighter_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/stealth_fighter_capture.rs"
    ));
}
#[cfg(local_validation)]
mod stealth_fighter_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/stealth_fighter_verification.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod stealth_unit_capture;
mod stealth_view;
mod sticky_bomb_icons;
#[cfg(local_validation)]
mod stinger_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/stinger_capture.rs"
    ));
}
#[cfg(local_validation)]
mod stinger_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/stinger_verification.rs"
    ));
}
#[cfg(local_validation)]
mod strategy_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/strategy_capture.rs"
    ));
}
#[cfg(any(test, local_validation))]
mod strategy_verification;
#[cfg(any(test, local_validation))]
mod structure_capture;
mod structure_view;
#[cfg(local_validation)]
mod supply_animation_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/supply_animation_verification.rs"
    ));
}
mod supply_data;
mod supply_presentation;
#[cfg(local_validation)]
mod supply_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/supply_verification.rs"
    ));
}
mod sway;
#[cfg(local_validation)]
mod technical_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/technical_verification.rs"
    ));
}
mod terrain;
#[cfg(local_validation)]
mod terrorist_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/terrorist_capture.rs"
    ));
}
#[cfg(local_validation)]
mod terrorist_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/terrorist_verification.rs"
    ));
}
#[cfg(local_validation)]
mod tractor_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/tractor_capture.rs"
    ));
}
#[cfg(local_validation)]
mod tractor_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/tractor_verification.rs"
    ));
}
#[cfg(local_validation)]
mod transport_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/transport_verification.rs"
    ));
}
mod tree_buffer;
mod tree_material;
#[cfg(local_validation)]
mod tunnel_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/tunnel_verification.rs"
    ));
}
#[cfg(local_validation)]
mod usa_research_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/usa_research_verification.rs"
    ));
}
mod veterancy_feedback;
mod visibility_data;
mod visibility_view;
mod w3d_emitter;
mod water_view;
mod waypoint_display;
mod weapon_fx;
#[cfg(local_validation)]
mod weapon_verification {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/weapon_verification.rs"
    ));
}
mod weather_view;
#[cfg(local_validation)]
mod world_capture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/world_capture.rs"
    ));
}
mod world_data;
mod world_hover;

use std::{error::Error, process::ExitCode};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Generals Rust: {error}");
            ExitCode::FAILURE
        }
    }
}

fn validate_arguments(arguments: &[String], validation: bool) -> Result<(), Box<dyn Error>> {
    let overlays: Vec<_> = arguments
        .iter()
        .filter_map(|argument| argument.strip_prefix("--content-overlay="))
        .collect();
    if overlays.len() > 1 || overlays.iter().any(|path| path.is_empty()) {
        return Err("Select exactly one nonempty content overlay path".into());
    }
    if !overlays.is_empty()
        && arguments.iter().any(|argument| {
            argument.starts_with("--verify-") || argument.starts_with("--benchmark-")
        })
    {
        return Err(
            "Content overlays currently support windowed playtests, captures and profiles only"
                .into(),
        );
    }
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--game-root" {
            let path = arguments.next().ok_or("--game-root requires a path")?;
            if path.is_empty() || path.starts_with("--") {
                return Err("--game-root requires a nonempty path".into());
            }
            continue;
        }
        if argument == "--fullscreen" || argument.eq_ignore_ascii_case("-noshellmap") {
            continue;
        }
        if argument.starts_with("--game-root=") {
            continue;
        }
        if argument.starts_with("--content-overlay=") {
            continue;
        }
        if !validation
            || (!INSTALLED_CHECKS.contains(&argument.as_str())
                && !PERFORMANCE_CHECKS.contains(&argument.as_str())
                && !CAPTURE_FLAGS.contains(&argument.as_str()))
        {
            return Err(format!("Unknown argument: {argument}").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod argument_tests {
    use super::validate_arguments;

    #[test]
    fn ordinary_launch_accepts_content_selection_and_rejects_validation_modes() {
        let normal = [
            "--game-root",
            "/private/My Game",
            "--content-overlay=chosen",
        ]
        .map(str::to_owned);
        assert!(validate_arguments(&normal, false).is_ok());
        for flag in super::INSTALLED_CHECKS
            .iter()
            .chain(super::PERFORMANCE_CHECKS)
            .chain(super::CAPTURE_FLAGS)
        {
            let arguments = [(*flag).to_owned()];
            assert!(validate_arguments(&arguments, false).is_err(), "{flag}");
            assert!(validate_arguments(&arguments, true).is_ok(), "{flag}");
        }
    }

    #[test]
    fn game_root_arguments_preserve_paths_and_reject_missing_values() {
        for arguments in [
            vec!["--game-root", "/private/My Game"],
            vec!["--game-root=/private/My Game"],
            vec!["--game-root", "/private/My Game", "--verify-skirmish"],
        ] {
            assert!(
                validate_arguments(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    true
                )
                .is_ok()
            );
        }
        for arguments in [
            vec!["--game-root"],
            vec!["--game-root", ""],
            vec!["--game-root", "--verify-skirmish"],
            vec!["--game-root=/private/game", "--unknown-option"],
        ] {
            assert!(
                validate_arguments(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    true
                )
                .is_err()
            );
        }
    }

    #[test]
    fn content_overlay_selection_cannot_be_duplicated_empty_or_silently_ignored() {
        for arguments in [
            vec!["--content-overlay=output/content-overlays/chosen"],
            vec![
                "--content-overlay=output/content-overlays/chosen",
                "--options-capture",
            ],
        ] {
            assert!(
                validate_arguments(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    true
                )
                .is_ok()
            );
        }
        for arguments in [
            vec!["--content-overlay="],
            vec!["--content-overlay=one", "--content-overlay=two"],
            vec!["--content-overlay=chosen", "--verify-skirmish"],
            vec!["--content-overlay=chosen", "--benchmark-skirmish"],
        ] {
            assert!(
                validate_arguments(
                    &arguments.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    true
                )
                .is_err()
            );
        }
    }
}

include!("validation_cases.rs");

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/entry.rs"
));

#[cfg(not(local_validation))]
fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if arguments.iter().any(|arg| arg == "--help") {
        println!(
            "Zero Hour Recast\nNo flags: open the game\nGame files: --game-root PATH\nContent selection: --content-overlay=PATH"
        );
        return Ok(());
    }
    validate_arguments(&arguments, false)?;
    let root = generals_assets::game_root()?;
    std::fs::create_dir_all(root.join("output"))?;
    let overlay = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--content-overlay="));
    playtest::run(&root, overlay.map(std::path::Path::new))
}
