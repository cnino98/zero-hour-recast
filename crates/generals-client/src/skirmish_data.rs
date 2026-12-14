//! Typed catalog assembly, authored rules and model bindings for shell and match loading.
use generals_assets::{
    content::{self, ContentFile, ContentLine, Declaration},
    virtual_assets::VirtualAssets,
    w3d::Model,
};
use generals_sim::skirmish::{
    AiRules, DAMAGE_TYPE_COUNT, DamageType, EconomyRules, Faction, GroupKind, Kind, Locomotor,
    MovementSurface, ProductionExit, UnitAi, UnitType,
};
use std::error::Error;

pub use fields::{
    blocks, duration_frames, field, finite_number, number, optional_number, scalar, source_real,
    text, unsigned,
};
pub use physical_ocl::motion_rules as shell_physics_rules;

pub use support::geometry;

pub struct SkirmishData {
    command_buttons: generals_sim::skirmish::command_button_hunt::Definitions,
    command_sets: std::collections::BTreeMap<String, Vec<String>>,
    disabled_sounds: [String; 4],
    deliveries: Vec<generals_sim::skirmish::deliver_payload::Rules>,
    pub gravity: f32,
    pub visibility: generals_sim::skirmish::visibility::VisibilityRules,
    pub types: Vec<UnitType>,
    pub models: Vec<Model>,
    pub economy: EconomyRules,
    pub ai: AiRules,
    pub progression: generals_sim::skirmish::ProgressionRules,
}

pub fn resolve_reskins(files: &mut [ContentFile]) -> Result<(), Box<dyn Error>> {
    reskins::resolve(files)
}

mod catalog;
#[cfg(all(test, local_validation))]
use catalog::module_repulsors_enabled;
pub use catalog::{feedback_templates, load, load_for_factions, load_for_shell};

mod unit_template;
#[cfg(all(test, local_validation))]
use unit_template::validate_health;
#[cfg(test)]
use unit_template::{active_body, body_health, body_kind};
use unit_template::{finish_type, unit_type};

mod unit_fields;
pub use unit_fields::ai_module;
#[cfg(test)]
use unit_fields::locomotor_surface;
use unit_fields::{
    armor_coefficients, damage_type, load_locomotor, locomotor_surface_mask, production_exit,
    unit_ai, weapon_aim_delta,
};

mod model_binding;
use catalog::load_roster_sources as source_files;
use general_roster::ROSTER;
use model_binding::bind_authored_model;
pub use model_binding::{
    conditional_draw_model, normal_draw_model, normal_model, optional_state_model, state_model,
};
#[cfg(test)]
use model_binding::{hide_idle_effects, normal_state, subobject_visibility};

pub use fields::{definition, fx_definition, has_flag};
use fields::{duration, normal_set, optional_text, placement_angle, selected_pair};

mod definitions;
use definitions::{fields, general_roster, reskins, support};
pub use definitions::{module_metadata, source_files, source_numbers};

mod combat;
use combat::{
    assisted_targeting, countermeasures, crushing, damage_fx, horde, laser_lifetime, microwave,
    point_defense, projectile_templates, turret, weapon_bonus_update, weapons, weapons_scatter,
};

mod lifecycle;
use lifecycle::{
    aircraft_death, behavior_data, create_object_die, creation, death_lifecycle, death_weapons,
    eject_pilot, helicopter_death, hive_body, lifetimes, object_creation, spawn, toppling,
};
pub use lifecycle::{death_callbacks, instant_death, structure_death};

mod movement;
use movement::{
    aircraft, airdrop_payloads, chinook, deployment, float_update, parking, stealth_fighter,
};
pub use movement::{locomotor, parachute, physical_ocl, railroad};

mod economy;
use economy::{
    auto_find_healing, capture, fake_buildings, income, maintenance, neutral_tech, production,
    reinforcement, research, salvage, supply_crippling, upgrades, veterancy,
};

mod containment;
use containment::{
    battle_bus, combat_bike, drones, garrisons, helix, hijacker, overlord, pilot_find_vehicle,
};

mod powers;
use powers::{
    cash_hack, cleanup, command_button_hunt, dynamic_shroud, emp, gps_scrambler, neutron_missile,
    nuclear_launcher, particle_uplink, power_ocl, sabotage, special_ability, special_power,
    special_power_completion, spectre, spy_vision, spy_vision_power, stealth, sticky_bomb,
    strategy, weapon_ocl,
};

mod world;
use world::{
    bone_fx, bridge_behavior, car_bombs, contamination, demo_trap, fire, hazards, map_crates,
    minefield, neutron_blast, unit_crate, veterancy_crate,
};

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/skirmish_data/installed_tests.rs"
));

#[cfg(test)]
mod admission_tests;

#[cfg(all(test, local_validation))]
mod body_admission_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/body_admission_tests.rs"
    ));
}

#[cfg(all(test, local_validation))]
mod general_china_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/general_china_tests.rs"
    ));
}

#[cfg(all(test, local_validation))]
mod hacker_disable {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/hacker_disable.rs"
    ));
}

#[cfg(all(test, local_validation))]
mod reinforcement_runtime_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/reinforcement_runtime_tests.rs"
    ));
}

#[cfg(test)]
mod tests;

#[cfg(all(test, local_validation))]
mod model_loading_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/skirmish_data/model_loading_tests.rs"
    ));
}
