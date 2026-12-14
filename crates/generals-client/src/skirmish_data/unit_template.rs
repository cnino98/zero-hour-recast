//! Source object composition, body and production admission.
use super::{
    ContentFile, ContentLine, DAMAGE_TYPE_COUNT, Declaration, Error, Faction, GroupKind, Kind,
    MovementSurface, UnitType, armor_coefficients, assisted_targeting, battle_bus, behavior_data,
    blocks, car_bombs, chinook, combat_bike, crushing, damage_fx, death_lifecycle, definition,
    demo_trap, deployment, duration, field, finite_number, fire, has_flag, hazards, hijacker,
    hive_body, laser_lifetime, load_locomotor, locomotor, maintenance, map_crates, microwave,
    neutral_tech, normal_set, optional_number, optional_text, overlord, parachute, physical_ocl,
    placement_angle, production, railroad, reinforcement, reskins, salvage, scalar, special_power,
    spectre, strategy, structure_death, support, text, toppling, turret, unit_ai, weapon_ocl,
    weapons,
};

pub(super) fn unit_type(
    files: &[ContentFile],
    object: &Declaration,
    faction: Faction,
    kind: Kind,
) -> Result<UnitType, Box<dyn Error>> {
    let body = active_body(files, object, kind)?;
    let (death_lifecycle, structure_death) = death_modules(files, object)?;
    let physical = physical_ocl::rules(files, object, death_lifecycle.as_ref())?;
    Ok(UnitType {
        command_set: optional_text(&object.lines, "CommandSet")?.into(),
        pristine_draws: Vec::new(),
        sway_updates: toppling::sway_updates(object)?,
        combat_drop_kill_fx: chinook::combat_drop_fx(object)?,
        laser_update: assisted_targeting::laser_update(object)?,
        behavior: behavior_data::load(files, object, kind)?,
        projectile_rules: crate::content::projectile_data::template_rules(files, object)?,
        body_kind: body_kind(&object.lines)?,
        body_damage_thresholds: overlord::thresholds(files)?,
        deliver_payload: reinforcement::transport(object)?,
        update_modules: Vec::new(),
        behavior_modules: Vec::new(),
        neutral_tech: neutral_tech::rules(&object.lines)?,
        minimum_health: body_minimum(body),
        build_rules: support::build_rules(&object.lines)?,
        battle_bus: battle_bus::load(files, object)?,
        combat_bike: combat_bike::load(files, object)?,
        live_physics: physical_ocl::live_rules(files, object)?,
        railroad: railroad::rules(object)?,
        aircraft: None,
        parking: None,
        fire: fire::rules(object)?,

        hive_body: hive_body::load(body)?,
        death_lifecycle,
        structure_death,
        demo_trap: demo_trap::load(files, object)?,
        spectre: spectre::gunship(files, object)?,
        spectre_deployments: spectre::deployments(files, object)?,
        special_powers: special_power::load(files, object)?,
        unpause_special_powers: special_power::load_unpause(files, object)?,
        deployment: deployment::load(object)?,
        hijacker: hijacker::load(object)?,
        parachute: parachute::load(files, object)?,
        physical,
        variations: salvage::words(&object.lines, 0, "BuildVariations"),
        reskin: reskins::parent(files, &object.name),
        salvage: salvage::load(files, object)?,
        attachment_bone: overlord::bone(object)?,
        attachment_point: [0.0; 3],
        attachment_thresholds: overlord::thresholds(files)?,
        battle_plan: strategy::load(files, object)?,
        contain: None,
        transport_slots: 0,
        kind_of: Vec::new(),
        turret: turret::load(object)?,
        secondary_turret: turret::load_secondary(object)?,
        turrets_linked: turret::linked(object)?,
        enter_guard: turret::enter_guard(object)?,
        sight: crate::content::visibility_data::sight(&object.lines)?,
        maintenance: maintenance::load(files, object)?,
        veterancy: generals_sim::skirmish::VeterancyRules::none(),
        progression: generals_sim::skirmish::UnitProgression::default(),
        name: object.name.clone(),
        faction,
        kind,
        selectable: support::selectable(&object.lines),
        scoring: support::scoring(&object.lines),
        ai: unit_ai(object)?,
        cost: support::build_cost(&object.lines)?,
        build_seconds: optional_number(&object.lines, "BuildTime", 1.0)?,
        max_health: body.map_or(Ok(0.0), |lines| body_health(lines, "MaxHealth"))?,
        initial_health: body.map_or(Ok(0.0), |lines| body_health(lines, "InitialHealth"))?,
        speed: 0.0,
        locomotor: locomotor::stationary(),
        locomotor_sets: generals_sim::skirmish::LocomotorSets::none(),
        preferred_height: 0.0,
        chinook: None,
        movement_surface: MovementSurface::Ground,
        group_kind: group_kind(&object.lines),
        crush: crushing::rules(&object.lines)?,
        production: production::quantities(object)?,
        additional_production: production::additional(object)?,
        production_queue_limit: production::queue_limit(object)?,
        production_disabled_types: production::disabled_types(object)?,
        production_doors: production::doors(object)?,
        buildable_objects: production::objects(files, object)?,
        location_weapons: production::location_weapons(files, object)?,
        factory_bib: production::factory_bib(&object.lines)?,
        weapon: generals_sim::skirmish::WeaponRules::unarmed(),
        secondary_weapon: None,
        tertiary_weapon: None,
        weapon_set_rules: generals_sim::skirmish::WeaponSetRules::independent(),
        weapon_upgrade_triggers: Vec::new(),
        armor: [1.0; DAMAGE_TYPE_COUNT],
        damage_fx: damage_fx::load(files, object)?,
        damaged_sound: optional_text(&object.lines, "SoundOnDamaged")?.into(),
        really_damaged_sound: optional_text(&object.lines, "SoundOnReallyDamaged")?.into(),
        fear_sound: optional_text(&object.lines, "VoiceFear")?.into(),
        supply: generals_sim::skirmish::supply::CollectorRules::NONE,
        geometry: physical_ocl::geometry(files, object)?,

        geometry_bounds: support::geometry_bounds(&object.lines)?,

        occlusion_delay: crate::content::container_data::occlusion_delay(files, object)?,
        fence_width: optional_number(&object.lines, "FenceWidth", 0.0)?,
        placement_angle: placement_angle(&object.lines)?,
        energy: support::energy(&object.lines)?,
    })
}

fn death_modules(
    files: &[ContentFile],
    object: &Declaration,
) -> Result<
    (
        Option<generals_sim::skirmish::death_lifecycle::Rules>,
        Option<generals_sim::skirmish::structure_death::Rules>,
    ),
    Box<dyn Error>,
> {
    let mut lifecycle = death_lifecycle::load(files, object)?;
    let structure = structure_death::load(files, object, lifecycle.as_mut())?;
    Ok((lifecycle, structure))
}

fn body_minimum(body: Option<&[ContentLine]>) -> f32 {
    // ImmortalBody::internalChangeHealth retains one hit point after every delta.
    if body.is_some_and(|lines| {
        lines[0]
            .tokens
            .get(1)
            .is_some_and(|name| name == "ImmortalBody")
    }) {
        1.0
    } else {
        0.0
    }
}

pub(super) fn body_kind(
    lines: &[ContentLine],
) -> Result<generals_sim::skirmish::BodyKind, Box<dyn Error>> {
    use generals_sim::skirmish::BodyKind;
    let bodies = blocks(lines, 0, "Body")?;
    let Some(body) = bodies.last() else {
        return Ok(BodyKind::Absent);
    };
    match body[0].tokens.get(1).map(String::as_str) {
        Some(
            "ActiveBody" | "StructureBody" | "HiveStructureBody" | "ImmortalBody" | "UndeadBody",
        ) => Ok(BodyKind::Active),
        Some("InactiveBody") => Ok(BodyKind::Inactive),
        Some("HighlanderBody") => Ok(BodyKind::Highlander),
        _ => Err("Unknown concrete Body factory inheritance".into()),
    }
}

pub(super) fn active_body<'a>(
    files: &'a [ContentFile],
    object: &'a Declaration,
    kind: Kind,
) -> Result<Option<&'a [ContentLine]>, Box<dyn Error>> {
    let bodies = blocks(&object.lines, 0, "Body")?;
    // Object::createModules retains every authored module; its release body
    // pointer is overwritten in module order. Map AddModule may append a body.
    let body = if bodies.is_empty()
        && (physical_ocl::OBJECTS.contains(&object.name.as_str())
            || map_crates::OBJECTS.contains(&object.name.as_str()))
    {
        // ThingFactory copies DefaultThingTemplate before parsing the new
        // object. GenericDebris retains that original inactive body module.
        let defaults = definition(files, "Object", "DefaultThingTemplate")?;
        let inherited = blocks(&defaults.lines, 0, "Body")?;
        if inherited.len() != 1
            || inherited[0][0]
                .tokens
                .get(1)
                .is_none_or(|name| name != "InactiveBody")
        {
            return Err("physical object requires the original default InactiveBody".into());
        }
        inherited.first().copied()
    } else {
        bodies.last().copied()
    };
    if body.is_none()
        && kind != Kind::Crate
        && field(&object.lines, 0, "BuildVariations").is_none_or(|line| line.tokens.len() == 1)
    {
        return Err("missing active body".into());
    }
    Ok(body)
}

pub(super) fn body_health(lines: &[ContentLine], key: &str) -> Result<f32, Box<dyn Error>> {
    if lines[0]
        .tokens
        .get(1)
        .is_some_and(|name| name == "InactiveBody")
    {
        Ok(0.0)
    } else {
        // ActiveBodyModuleData initializes both health fields to zero. Some
        // original scenery intentionally declares an otherwise empty body.
        field(lines, 1, key).map_or(Ok(0.0), |line| finite_number(scalar(line)?))
    }
}

pub(super) fn finish_type(
    files: &[ContentFile],
    object: &Declaration,
    mut stats: UnitType,
) -> Result<UnitType, Box<dyn Error>> {
    if !matches!(
        stats.ai.update,
        generals_sim::skirmish::UnitAiUpdate::Absent
    ) && !locomotor::normal_set(&object.lines)?.is_empty()
    {
        load_locomotor(&mut stats, files, object)?;
    }
    crate::content::container_data::load(files, object, &mut stats)?;
    weapons::load(files, object, &mut stats)?;
    car_bombs::weapon_set(files, object, &mut stats)?;
    stats.maintenance.subdual = microwave::body(active_body(files, object, stats.kind)?)?;
    weapons::global_bonuses(files, &mut stats)?;
    fire::load(files, &mut stats)?;
    weapon_ocl::load(files, &mut stats)?;
    hazards::load(files, &mut stats)?;
    let name = normal_set(&object.lines, "ArmorSet")?
        .map_or(Ok("NoArmor"), |set| text(set, 1, "Armor"))?;
    let armor = definition(files, "Armor", name)?;
    stats.armor = armor_coefficients(&armor.lines)?;
    supply_collector(&mut stats, object)?;
    laser_lifetime::bind(files, &mut stats)?;
    validate_health(&stats)?;
    Ok(stats)
}

pub(super) fn validate_health(stats: &UnitType) -> Result<(), Box<dyn Error>> {
    if (stats.initial_health <= 0.0
        && (stats.max_health != 0.0 || stats.initial_health < 0.0)
        && !matches!(stats.body_kind, generals_sim::skirmish::BodyKind::Inactive)
        && !matches!(stats.kind, Kind::Crate | Kind::Effect)
        && stats.variations.is_empty())
        || stats.max_health < stats.initial_health
        || !stats.build_seconds.is_finite()
        || stats.build_seconds < 0.0
        || (stats.build_seconds <= 0.0 && stats.behavior.mobs.is_empty())
    {
        return Err("invalid health or build time".into());
    }
    Ok(())
}

fn supply_collector(stats: &mut UnitType, object: &Declaration) -> Result<(), Box<dyn Error>> {
    for module in blocks(&object.lines, 0, "Behavior")? {
        if module[0].tokens.get(1).is_some_and(|name| {
            ["ChinookAIUpdate", "SupplyTruckAIUpdate", "WorkerAIUpdate"].contains(&name.as_str())
        }) {
            // SupplyTruckAIUpdateModuleData (also the Chinook base) defaults all three to zero.
            stats.supply.capacity = field(module, 1, "MaxBoxes")
                .map(scalar)
                .transpose()?
                .unwrap_or("0")
                .parse()?;
            stats.supply.gather_seconds = field(module, 1, "SupplyWarehouseActionDelay")
                .map_or(Ok(0.0), |_| {
                    duration(module, 1, "SupplyWarehouseActionDelay")
                })?;
            stats.supply.dropoff_seconds = field(module, 1, "SupplyCenterActionDelay")
                .map_or(Ok(0.0), |_| duration(module, 1, "SupplyCenterActionDelay"))?;
        }
    }
    Ok(())
}

fn group_kind(lines: &[ContentLine]) -> GroupKind {
    if has_flag(lines, "KindOf", "PRODUCED_AT_HELIPAD") {
        GroupKind::Helicopter
    } else if has_flag(lines, "KindOf", "AIRCRAFT") {
        GroupKind::Aircraft
    } else if has_flag(lines, "KindOf", "INFANTRY") {
        GroupKind::Infantry
    } else if has_flag(lines, "KindOf", "VEHICLE") {
        GroupKind::Vehicle
    } else {
        GroupKind::Other
    }
}
