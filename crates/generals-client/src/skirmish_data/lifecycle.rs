//! Source importers for lifecycle rules.
pub(in crate::skirmish_data) mod aircraft_death;
pub(in crate::skirmish_data) mod behavior_data;
pub(in crate::skirmish_data) mod create_object_die;
pub(in crate::skirmish_data) mod creation;
pub mod death_callbacks;
pub(in crate::skirmish_data) mod death_lifecycle;
pub(in crate::skirmish_data) mod death_weapons;
pub(in crate::skirmish_data) mod eject_pilot;
pub(in crate::skirmish_data) mod helicopter_death;
pub(in crate::skirmish_data) mod hive_body;
pub mod instant_death;
pub(in crate::skirmish_data) mod lifetimes;
pub(in crate::skirmish_data) mod object_creation;
pub(in crate::skirmish_data) mod spawn;
pub mod structure_death;
pub(in crate::skirmish_data) mod toppling;
