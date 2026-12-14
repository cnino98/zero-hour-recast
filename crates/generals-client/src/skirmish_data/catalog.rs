//! Catalog assembly and handoff to authoritative simulation.
use super::{
    AiRules, ContentFile, ContentLine, EconomyRules, Error, Faction, Kind, ROSTER, SkirmishData,
    VirtualAssets, aircraft_death, bind_authored_model, command_button_hunt, content, definition,
    duration_frames, fake_buildings, field, finish_type, finite_number, garrisons, general_roster,
    hazards, helicopter_death, income, locomotor, maintenance, normal_model, number,
    optional_number, power_ocl, production, reinforcement, resolve_reskins, scalar, source_files,
    unit_type, unsigned, veterancy,
};

use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;
// GameData gravity is authored per second squared; Locomotor uses logic frames.
const GRAVITY_FRAME_SCALE: f32 =
    (1.0 / LOGIC_FRAMES_PER_SECOND_REAL) * (1.0 / LOGIC_FRAMES_PER_SECOND_REAL);

impl SkirmishData {
    pub fn into_simulation(
        self,
        terrain: generals_sim::terrain::TerrainMap,
        layout: generals_sim::skirmish::MapLayout,
    ) -> Result<generals_sim::skirmish::Skirmish, Box<dyn Error>> {
        self.into_mode(terrain, layout, false)
    }

    pub fn into_shell(
        self,
        terrain: generals_sim::terrain::TerrainMap,
        layout: generals_sim::skirmish::MapLayout,
    ) -> Result<generals_sim::skirmish::Skirmish, Box<dyn Error>> {
        self.into_mode(terrain, layout, true)
    }

    fn into_mode(
        self,
        terrain: generals_sim::terrain::TerrainMap,
        layout: generals_sim::skirmish::MapLayout,
        shell: bool,
    ) -> Result<generals_sim::skirmish::Skirmish, Box<dyn Error>> {
        let mut simulation = if shell {
            generals_sim::skirmish::Skirmish::new_shell(
                terrain,
                self.types,
                self.economy,
                self.ai,
                layout,
            )?
        } else {
            generals_sim::skirmish::Skirmish::new(
                terrain,
                self.types,
                Faction::Usa,
                Faction::China,
                self.economy,
                self.ai,
                layout,
            )?
        };
        simulation.gravity = self.gravity;
        simulation.configure_delivery_lists(self.deliveries)?;
        simulation.configure_disabled_sounds(self.disabled_sounds);
        simulation.configure_command_sets(self.command_sets)?;
        simulation.configure_command_buttons(self.command_buttons);
        simulation.configure_progression(self.progression)?;
        simulation.configure_visibility(self.visibility)?;
        Ok(simulation)
    }
}

pub fn load(
    assets: &VirtualAssets,
    records: &[generals_assets::map::MapObject],
) -> Result<SkirmishData, Box<dyn Error>> {
    load_for_factions(assets, records, &[])
}

/// Load the base catalog and the source-reachable objects of selected factions.
pub fn load_for_factions(
    assets: &VirtualAssets,
    records: &[generals_assets::map::MapObject],
    factions: &[Faction],
) -> Result<SkirmishData, Box<dyn Error>> {
    load_catalog(assets, records, factions, &[])
}

pub fn load_for_shell(
    assets: &VirtualAssets,
    records: &[generals_assets::map::MapObject],
    metadata: &generals_assets::scripts::MapScripts,
    templates: &[String],
) -> Result<SkirmishData, Box<dyn Error>> {
    let factions = general_roster::shell_factions(metadata)?;
    load_catalog(assets, records, &factions, templates)
}

fn load_catalog(
    assets: &VirtualAssets,
    records: &[generals_assets::map::MapObject],
    factions: &[Faction],
    templates: &[String],
) -> Result<SkirmishData, Box<dyn Error>> {
    let roster_files = load_roster_sources(assets)?;
    let mut types = Vec::new();
    let mut models = Vec::new();
    let mut roster: Vec<_> = ROSTER
        .iter()
        .map(|(name, faction, kind)| (String::from(*name), *faction, *kind))
        .collect();
    let placed = if templates.is_empty() {
        garrisons::templates(&roster_files, records)?
    } else {
        garrisons::templates_with_extra(&roster_files, records, templates)?
    };
    roster.extend(
        placed
            .into_iter()
            .map(|(name, kind)| (name.to_owned(), Faction::Civilian, kind)),
    );
    loop {
        let selected: Vec<_> = roster.iter().map(|(name, _, _)| name.as_str()).collect();
        let fields = hazards::field_templates(&roster_files, &selected)?;
        if fields.is_empty() {
            break;
        }
        roster.extend(
            fields
                .into_iter()
                .map(|name| (name.to_owned(), Faction::Civilian, Kind::Effect)),
        );
    }
    general_roster::extend(assets, factions, &mut roster)?;
    let (files, metadata) = source_files::with_runtime_dependencies(assets, &mut roster)?;
    if !templates.is_empty() {
        general_roster::classify_shell(assets, &files, &mut roster[ROSTER.len()..])?;
    }
    let selected: Vec<_> = roster.iter().map(|(name, _, _)| name.as_str()).collect();
    let mut deliveries = reinforcement::lists(&files, &selected)?;
    deliveries.extend(power_ocl::deliveries(&files, &selected)?);
    let repulsors_enabled = module_repulsors_enabled(assets)?;
    income::validate_command(&files)?;
    let mut failures = Vec::new();
    for (name, faction, kind) in roster {
        let loaded = (|| -> Result<_, Box<dyn Error>> {
            let object = definition(&files, "Object", &name)?;
            let mut stats = unit_type(&files, object, faction, kind)
                .and_then(|mut unit| {
                    power_ocl::append_delivery_weapons(&files, &deliveries, &mut unit)?;
                    finish_type(&files, object, unit)
                })
                .map_err(|error| format!("{name}: {error}"))?;
            veterancy::load(&files, object, &mut stats)
                .map_err(|error| format!("{name} veterancy: {error}"))?;
            fake_buildings::load(&files, object, &mut stats)
                .map_err(|error| format!("{name} fake-building rules: {error}"))?;
            let model =
                normal_model(assets, object).map_err(|error| format!("{name} model: {error}"))?;
            bind_authored_model(object, &model, &mut stats, &name)?;
            stats.update_modules = metadata
                .get(&name)
                .ok_or_else(|| format!("{name}: missing ordered module metadata"))?
                .runtime_registrations(repulsors_enabled);
            stats.behavior_modules = metadata
                .get(&name)
                .ok_or_else(|| format!("{name}: missing ordered behavior metadata"))?
                .runtime_behaviors(&files)?;
            generals_sim::skirmish::module_updates::validate_registrations(&stats)?;
            Ok((stats, model))
        })();
        match loaded {
            Ok((stats, model)) => {
                types.push(stats);
                models.push(model);
            }
            Err(error) => failures.push(format!("{name}: {error}")),
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n").into());
    }
    aircraft_death::validate_targets(&types)?;
    helicopter_death::validate(&types)?;
    let global = &definition(&files, "GameData", "")?.lines;
    let economy = economy_rules(global)?;
    maintenance::validate_hole_references(&types)?;
    let progression = crate::content::progression_data::load(assets, &files, &mut types)?;
    let disabled_sounds = disabled_sounds(&files)?;
    Ok(SkirmishData {
        deliveries,
        command_buttons: command_button_hunt::definitions(&files)?,
        disabled_sounds,
        command_sets: production::command_sets(&files)?,
        gravity: locomotor::per_frame(global, 0, "Gravity", -1.0, GRAVITY_FRAME_SCALE)?,
        visibility: crate::content::visibility_data::rules(assets, global)?,
        progression,
        types,
        models,
        economy,
        ai: ai_rules(assets)?,
    })
}

fn economy_rules(global: &[ContentLine]) -> Result<EconomyRules, Box<dyn Error>> {
    Ok(EconomyRules {
        allowed_build_height_variation: number(global, 0, "AllowedHeightVariationForBuilding")?,
        min_build_edge_distance: number(global, 0, "MinDistFromEdgeOfMapForBuild")?,
        starting_cash: unsigned(global, 0, "DefaultStartingCash")?,
        supply_value: unsigned(global, 0, "ValuePerSupplyBox")?,
        supply_build_border: number(global, 0, "SupplyBuildBorder")?,
        low_energy_penalty_modifier: number(global, 0, "LowEnergyPenaltyModifier")?,
        min_low_energy_production_speed: number(global, 0, "MinLowEnergyProductionSpeed")?,
        max_low_energy_production_speed: number(global, 0, "MaxLowEnergyProductionSpeed")?,
    })
}

pub(super) fn load_roster_sources(
    assets: &VirtualAssets,
) -> Result<Vec<ContentFile>, Box<dyn Error>> {
    let mut files = source_files::lexical(assets, false)?;
    resolve_reskins(&mut files)?;
    Ok(files)
}

pub fn feedback_templates(catalog: &[generals_sim::skirmish::UnitType]) -> Vec<&str> {
    catalog
        .iter()
        .filter(|unit| unit.laser_update.is_some())
        .map(|unit| unit.name.as_str())
        .collect()
}

fn ai_rules(assets: &VirtualAssets) -> Result<AiRules, Box<dyn Error>> {
    let mut rules = AiRules::default();
    // AI::init loads the defaults first, then the installation's override file.
    for path in ["data/ini/default/aidata.ini", "data/ini/aidata.ini"] {
        let file = content::scan(assets.read(path)?)?;
        if file.declarations.is_empty()
            && file.unclassified.is_empty()
            && file.diagnostics.is_empty()
        {
            continue;
        }
        let data = definition(std::slice::from_ref(&file), "AIData", "")?;
        if let Some(line) = field(&data.lines, 0, "EnableRepulsors") {
            rules.repulsors_enabled = match scalar(line)?.to_ascii_lowercase().as_str() {
                "yes" => true,
                "no" => false,
                _ => return Err("invalid AIData EnableRepulsors".into()),
            };
        }
        if let Some(line) = field(&data.lines, 0, "WallHeight") {
            rules.wall_height = finite_number(scalar(line)?)?;
        }
        if let Some(line) = field(&data.lines, 0, "RepulsedDistance") {
            rules.repulsed_distance = finite_number(scalar(line)?)?;
        }
        if let Some(line) = field(&data.lines, 0, "AICrushesInfantry") {
            rules.crushes_infantry = match scalar(line)?.to_ascii_lowercase().as_str() {
                "yes" => true,
                "no" => false,
                _ => return Err("invalid AIData AICrushesInfantry".into()),
            };
        }
        if let Some(line) = field(&data.lines, 0, "AttackUsesLineOfSight") {
            rules.attack_uses_line_of_sight = match scalar(line)?.to_ascii_lowercase().as_str() {
                "yes" => true,
                "no" => false,
                _ => return Err("invalid AIData AttackUsesLineOfSight".into()),
            };
        }
        for (name, value) in [
            ("ForceIdleMSEC", &mut rules.force_idle_frames),
            ("GuardChaseUnitsDuration", &mut rules.guard_chase_frames),
            ("GuardEnemyScanRate", &mut rules.guard_scan_frames),
            (
                "GuardEnemyReturnScanRate",
                &mut rules.guard_return_scan_frames,
            ),
        ] {
            if let Some(line) = field(&data.lines, 0, name) {
                *value = duration_frames(line)?;
            }
        }
        for (name, value) in [
            (
                "MaxRetaliationDistance",
                &mut rules.max_retaliation_distance,
            ),
            (
                "RetaliationFriendsRadius",
                &mut rules.retaliation_friends_radius,
            ),
            ("GuardInnerModifierHuman", &mut rules.guard_inner_human),
            ("GuardOuterModifierHuman", &mut rules.guard_outer_human),
            ("GuardInnerModifierAI", &mut rules.guard_inner_ai),
            ("GuardOuterModifierAI", &mut rules.guard_outer_ai),
            ("MinDistanceForGroup", &mut rules.min_distance_for_group),
            ("DistanceRequiresGroup", &mut rules.distance_requires_group),
            (
                "AIDozerBoredRadiusModifier",
                &mut rules.dozer_bored_radius_modifier,
            ),
        ] {
            if let Some(line) = field(&data.lines, 0, name) {
                *value = finite_number(scalar(line)?)?;
            }
        }
        for (name, value) in [
            ("MinInfantryForGroup", &mut rules.min_infantry_for_group),
            ("MinVehiclesForGroup", &mut rules.min_vehicles_for_group),
        ] {
            if let Some(line) = field(&data.lines, 0, name) {
                *value = scalar(line)?.parse()?;
            }
        }
    }
    let game = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let data = definition(std::slice::from_ref(&game), "GameData", "")?;
    rules.unit_damaged_threshold = number(&data.lines, 0, "UnitDamagedThreshold")?;
    rules.group_move_gather_factor = optional_number(
        &data.lines,
        "GroupMoveClickToGatherAreaFactor",
        rules.group_move_gather_factor,
    )?;
    Ok(rules)
}

// AI::init reads defaults, then installed/map-effective AIData. TAiData defaults false.
pub(super) fn module_repulsors_enabled(assets: &VirtualAssets) -> Result<bool, Box<dyn Error>> {
    let mut enabled = false;
    for path in ["data/ini/default/aidata.ini", "data/ini/aidata.ini"] {
        let file = content::scan(assets.read(path)?)?;
        for declaration in &file.declarations {
            if declaration.kind != "AIData" {
                continue;
            }
            if let Some(line) = field(&declaration.lines, 0, "EnableRepulsors") {
                enabled = match scalar(line)?.to_ascii_lowercase().as_str() {
                    "yes" => true,
                    "no" => false,
                    _ => return Err("invalid AIData EnableRepulsors".into()),
                };
            }
        }
    }
    Ok(enabled)
}

fn disabled_sounds(files: &[ContentFile]) -> Result<[String; 4], Box<dyn Error>> {
    let misc = definition(files, "MiscAudio", "")?;
    let keys = [
        "BuildingDisabled",
        "BuildingReenabled",
        "VehicleDisabled",
        "VehicleReenabled",
    ];
    let values = keys.map(|key| {
        field(&misc.lines, 0, key)
            .map(scalar)
            .transpose()
            .map(|value| value.unwrap_or_default().to_owned())
    });
    let [
        building_disabled,
        building_enabled,
        vehicle_disabled,
        vehicle_enabled,
    ] = values;
    Ok([
        building_disabled?,
        building_enabled?,
        vehicle_disabled?,
        vehicle_enabled?,
    ])
}
