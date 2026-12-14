//! Asset-free case helpers and optional installed scenario dispatch.
//! This entire namespace is absent from the ordinary game executable.
#[cfg(local_validation)]
use crate::{arguments, playtest, render::render_performance};
#[cfg(local_validation)]
use std::error::Error;

include!("validation/cases.rs");

#[cfg(all(test, local_validation))]
pub mod gpu_test {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/gpu_test.rs"
    ));
}

pub fn accepts(flag: &str) -> bool {
    INSTALLED_CHECKS.contains(&flag)
        || PERFORMANCE_CHECKS.contains(&flag)
        || CAPTURE_FLAGS.contains(&flag)
}

pub mod air_support_capture;
pub mod aircraft_capture;
pub mod aircraft_verification;
pub mod angry_mob_capture;
pub mod angry_mob_verification;
pub mod capture_framing;
pub mod china_aircraft_capture;
pub mod china_aircraft_verification;
pub mod ecm_capture;
pub mod ecm_verification;
pub mod infantry_verification;
pub mod infiltrator_capture;
pub mod infiltrator_verification;
pub mod jarmen_capture;
pub mod jarmen_verification;
pub mod microwave_capture;
pub mod microwave_verification;
pub mod opponent_verification;
pub mod sentry_capture;
pub mod sentry_verification;
pub mod skirmish_verification;
pub mod stealth_unit_capture;
pub mod strategy_verification;
pub mod structure_capture;
pub mod world_interaction_capture;

// Installed-only modules share the same filename contract as the case harness.
#[cfg(local_validation)]
macro_rules! installed_modules {
    ($($name:ident),* $(,)?) => {
        $(pub mod $name {
            include!(concat!(env!("GENERALS_LOCAL_VALIDATION"), "/client/", stringify!($name), ".rs"));
        })*
    };
}

#[cfg(local_validation)]
installed_modules! {
    aircraft_crash_capture,
    all_ai_verification,
    artillery_capture,
    artillery_verification,
    aurora_capture,
    aurora_verification,
    battle_bus_capture,
    battle_bus_verification,
    capture_verification,
    car_bomb_capture,
    china_power_capture,
    china_power_verification,
    cleanup_verification,
    crawler_verification,
    defense_performance,
    demo_trap_capture,
    demo_trap_verification,
    disarm_capture,
    disarm_verification,
    drone_capture,
    drone_verification,
    fake_building_capture,
    fake_building_verification,
    feedback_verification,
    fire_capture,
    fire_verification,
    firebase_capture,
    firebase_verification,
    general_verification,
    gla_power_capture,
    ground_ability_capture,
    ground_integration_verification,
    hacker_verification,
    helix_capture,
    helix_verification,
    hijacker_capture,
    hijacker_verification,
    horde_verification,
    income_verification,
    lightpulse_capture,
    maintenance_verification,
    neutral_expanded_capture,
    neutral_expanded_verification,
    neutral_tech_capture,
    neutral_tech_verification,
    observer_memory_capture,
    outpost_capture,
    outpost_verification,
    paladin_capture,
    placement_verification,
    point_defense_capture,
    point_defense_verification,
    production_verification,
    progression_verification,
    projectile_verification,
    recon_capture,
    reinforcement_pad_capture,
    research_capture,
    results_verification,
    sabotage_verification,
    speaker_capture,
    speaker_verification,
    stealth_fighter_capture,
    stealth_fighter_verification,
    stinger_capture,
    stinger_verification,
    strategy_capture,
    superweapon_capture,
    supply_animation_verification,
    supply_verification,
    technical_verification,
    terrorist_capture,
    terrorist_verification,
    tractor_capture,
    tractor_verification,
    transport_verification,
    tunnel_verification,
    usa_research_verification,
    weapon_verification,
    world_capture,
}

#[cfg(all(test, local_validation))]
installed_modules!(gla_power_verification);

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/entry.rs"
));
