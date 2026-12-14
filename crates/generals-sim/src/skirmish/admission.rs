//! Bounds and consistency checks for authored catalogs and map layouts.
use super::{
    BodyKind, EconomyRules, Kind, MapLayout, UnitType, battle_plan, containment, countermeasures,
    create_object_die, drones, eject_pilot, healing, horde, income, locomotor, maintenance,
    microwave, minefield, object_creation, overlord, point_defense, salvage, spawn, spy_vision,
    tunnel, veterancy, weapons,
};

// Existing map/catalog admission boundaries. These preserve port validation;
// they are not replacements for parsed source gameplay rules.
const MIN_SKIRMISH_STARTS: usize = 2;
const MAX_SKIRMISH_STARTS: usize = 8;
const MAX_ADMITTED_BUILD_SECONDS: f32 = 3600.0;
const MAX_ADMITTED_UNIT_SPEED: f32 = 1000.0;
const MAX_ADMITTED_SUPPLY_CAPACITY: u32 = 100;
const MAX_ADMITTED_DOCK_APPROACHES: usize = 64;

pub(super) fn validate_layout(layout: &MapLayout) -> Result<(), &'static str> {
    if !layout.partition_cell_size.is_finite() || layout.partition_cell_size < 1.0 {
        return Err("Invalid partition cell size");
    }
    if !(MIN_SKIRMISH_STARTS..=MAX_SKIRMISH_STARTS).contains(&layout.starts.len()) {
        return Err("Map requires between two and eight player starts");
    }
    Ok(())
}

pub(super) fn validate_catalog(
    catalog: &[UnitType],
    rules: &EconomyRules,
) -> Result<(), &'static str> {
    validate_economy(rules)?;
    tunnel::validate(catalog)?;
    containment::validate(catalog)?;
    countermeasures::validate(catalog)?;
    if catalog.is_empty() {
        return Err("Empty unit catalog");
    }
    for unit in catalog {
        battle_plan::validate(unit)?;
        salvage::validate(unit, catalog)?;
        maintenance::validate(unit, catalog)?;
        minefield::validate(unit, catalog)?;
        overlord::validate(unit, catalog)?;
        horde::validate(unit)?;
        eject_pilot::validate(unit, catalog)?;
        create_object_die::validate(unit, catalog)?;
        object_creation::validate_weapon_lists(unit, catalog)?;
        spy_vision::validate(&unit.behavior.spy_vision)?;
        microwave::validate(unit.maintenance.subdual.as_ref())?;
        point_defense::validate(unit)?;
        drones::validate(unit, catalog)?;
        spawn::validate(unit, catalog)?;
        if let Some(rules) = &unit.behavior.hacking {
            income::validate(rules)?;
        }

        veterancy::validate(unit)?;
        locomotor::validate(&unit.locomotor)?;
        for variant in unit
            .locomotor_sets
            .normal
            .iter()
            .chain(&unit.locomotor_sets.wander)
            .chain(&unit.locomotor_sets.panic)
        {
            locomotor::validate(&variant.locomotor)?;
            if !variant.speed.is_finite() || variant.speed <= 0.0 {
                return Err("Invalid surface locomotor speed");
            }
        }
        weapons::validate(unit)?;
        validate_unit_values(unit)?;
        if unit.behavior.production_exit.as_ref().is_some_and(|exit| {
            exit.create
                .iter()
                .chain(&exit.rally)
                .any(|value| !value.is_finite())
        }) {
            return Err("Invalid production exit coordinates");
        }
        if unit.speed > 0.0 && unit.locomotor.turn_rate <= 0.0 {
            return Err("Moving unit has no turn rate");
        }
        validate_supply(unit)?;
        healing::validate(unit)?;
    }
    Ok(())
}

fn validate_unit_values(unit: &UnitType) -> Result<(), &'static str> {
    let values = [
        unit.build_seconds,
        unit.max_health,
        unit.initial_health,
        unit.speed,
        unit.locomotor.speed_damaged,
        unit.locomotor.turn_rate,
        unit.locomotor.turn_rate_damaged,
        unit.supply.gather_seconds,
        unit.supply.dropoff_seconds,
        unit.supply.scan_distance,
        unit.geometry.major,
        unit.geometry.minor,
        unit.geometry.height,
        unit.geometry_bounds.center_height,
        unit.geometry_bounds.sphere_radius,
        unit.geometry_bounds.max_height,
        unit.fence_width,
        unit.factory_bib.exit_width,
        unit.factory_bib.extra_width,
    ];
    if values
        .iter()
        .chain(&unit.armor)
        .any(|value| !value.is_finite() || *value < 0.0)
        || (unit.build_seconds <= 0.0 && unit.behavior.mobs.is_empty())
        || unit.build_seconds > MAX_ADMITTED_BUILD_SECONDS
        || (unit.initial_health <= 0.0
            && unit.max_health > 0.0
            && !matches!(unit.body_kind, BodyKind::Inactive)
            && unit.kind != Kind::Effect
            && unit.kind != Kind::Crate
            && unit.variations.is_empty())
        || unit.initial_health > unit.max_health
        || !unit.placement_angle.is_finite()
        || unit.speed > MAX_ADMITTED_UNIT_SPEED
        || !unit.locomotor.turn_pivot_offset.is_finite()
        || !unit.locomotor.damage_health_threshold.is_finite()
        || !(0.0..=1.0).contains(&unit.locomotor.damage_health_threshold)
        || !(0..=2).contains(&unit.locomotor.move_priority)
        || i16::try_from(unit.energy).is_err()
    {
        eprintln!(
            "Invalid source values for {}: build {}, health {}/{}, speed {}, geometry [{}, {}, {}]",
            unit.name,
            unit.build_seconds,
            unit.initial_health,
            unit.max_health,
            unit.speed,
            unit.geometry.major,
            unit.geometry.minor,
            unit.geometry.height
        );
        return Err("Invalid unit source values");
    }
    Ok(())
}

fn validate_economy(rules: &EconomyRules) -> Result<(), &'static str> {
    if rules.supply_value == 0
        || !rules.supply_build_border.is_finite()
        || rules.supply_build_border < 0.0
        || !rules.low_energy_penalty_modifier.is_finite()
        || rules.low_energy_penalty_modifier < 0.0
        || !rules.min_low_energy_production_speed.is_finite()
        || !rules.max_low_energy_production_speed.is_finite()
        || rules.min_low_energy_production_speed <= 0.0
        || rules.max_low_energy_production_speed < rules.min_low_energy_production_speed
        || rules.max_low_energy_production_speed > 1.0
    {
        return Err("Invalid economy source values");
    }
    Ok(())
}

fn validate_supply(unit: &UnitType) -> Result<(), &'static str> {
    if unit.supply.capacity > MAX_ADMITTED_SUPPLY_CAPACITY
        || (unit.supply.capacity > 0
            && (unit.supply.gather_seconds <= 0.0
                || unit.supply.dropoff_seconds <= 0.0
                || unit.supply.scan_distance <= 0.0))
    {
        return Err("Invalid supply collector source values");
    }
    if unit.supply.dock.as_ref().is_some_and(|dock| {
        dock.approaches.len() > MAX_ADMITTED_DOCK_APPROACHES
            || dock
                .approaches
                .iter()
                .chain(&dock.enter)
                .chain(&dock.action)
                .chain(&dock.exit)
                .flatten()
                .any(|value| !value.is_finite())
    }) {
        return Err("Invalid supply docking bones");
    }
    Ok(())
}
