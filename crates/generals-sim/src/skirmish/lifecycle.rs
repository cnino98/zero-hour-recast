//! Object initialization, health, death and deferred deletion.

pub mod auto_find_healing;
pub(super) mod behavior_instances;
pub(super) mod body_geometry;
pub mod create_object_die;
pub(super) mod creation;
pub mod death_callbacks;
pub mod death_lifecycle;
pub(super) mod deletion;
pub(super) mod healing;
pub mod height_die;
pub mod hive_body;
pub mod instant_death;
pub(super) mod lifetime;
pub mod object_creation;
pub(super) mod object_factory;
pub(super) mod object_helpers;
pub(super) mod object_state;
pub mod physical_ocl;
pub(super) mod prone;
pub mod spawn;
pub mod structure_death;
pub mod toppling;
