use super::movement::{cell_center, distance_squared};
use super::*;
use std::f32::consts::PI;

mod ai_orders_scenarios;
mod combat_scenarios;
mod construction_scenarios;
mod movement_scenarios;
mod outcomes_scenarios;
mod performance;
mod placement;
mod production_scenarios;
mod progression_scenarios;
mod startup_scenarios;
mod supply_scenarios;

fn fixture_kind_flags(kind: Kind) -> Vec<String> {
    let mut flags = vec![fixture_kind(kind).into()];
    if kind.is_building() {
        flags.push("IMMOBILE".into());
    }
    if kind == Kind::SupplyCenter {
        flags.push("CANNOT_BUILD_NEAR_SUPPLIES".into());
    }
    if kind == Kind::Builder {
        flags.push("DOZER".into());
    }
    flags
}

pub(super) fn fixture_type(faction: Faction, kind: Kind) -> UnitType {
    let mut unit = fixture_data(faction, kind);
    register_fixture_updates(&mut unit);
    unit
}

fn fixture_data(faction: Faction, kind: Kind) -> UnitType {
    UnitType {
        command_set: String::new(),
        pristine_draws: Vec::new(),
        sway_updates: 0,
        combat_drop_kill_fx: None,
        laser_update: None,
        behavior: fixture_behavior(kind),
        projectile_rules: Vec::new(),
        body_kind: BodyKind::Active,
        body_damage_thresholds: [0.5, 0.1],
        deliver_payload: None,
        update_modules: fixture_update_helpers(matches!(kind, Kind::Tank | Kind::Infantry)),
        behavior_modules: Vec::new(),
        build_rules: fixture_build_rules(),
        neutral_tech: NeutralTechRules::none(),
        minimum_health: 0.0,
        battle_bus: None,
        combat_bike: None,
        live_physics: None,
        railroad: None,
        aircraft: None,
        parking: None,
        fire: None,

        hive_body: None,
        death_lifecycle: None,
        structure_death: None,
        demo_trap: Vec::new(),
        spectre: None,
        spectre_deployments: Vec::new(),
        special_powers: Vec::new(),
        unpause_special_powers: Vec::new(),
        deployment: None,
        hijacker: None,
        parachute: None,
        physical: None,
        battle_plan: None,
        variations: Vec::new(),
        reskin: None,
        salvage: salvage::Rules::none(),
        attachment_bone: None,
        attachment_point: [0.0; 3],
        attachment_thresholds: [0.5, 0.1],
        contain: None,
        transport_slots: 1,
        kind_of: fixture_kind_flags(kind),
        turret: None,
        secondary_turret: None,
        turrets_linked: false,
        enter_guard: false,
        sight: visibility::Sight::new(150.0),
        maintenance: fixture_maintenance(kind),
        veterancy: super::VeterancyRules::none(),
        name: String::from("Fixture"),
        faction,
        kind,
        selectable: true,
        scoring: fixture_scoring(kind),
        progression: UnitProgression::default(),
        ai: fixture_ai(faction, kind),
        cost: if kind.is_building() { 1500 } else { 200 },
        build_seconds: if kind.is_building() { 10.0 } else { 5.0 },
        max_health: if kind.is_building() { 1000.0 } else { 100.0 },
        initial_health: if kind.is_building() { 1000.0 } else { 100.0 },
        speed: if kind.is_building() { 0.0 } else { 30.0 },
        locomotor: fixture_locomotor(!kind.is_building()),
        locomotor_sets: LocomotorSets::none(),
        weapon: fixture_weapon(matches!(kind, Kind::Tank | Kind::Infantry)),
        secondary_weapon: None,
        tertiary_weapon: None,
        weapon_set_rules: WeaponSetRules::independent(),
        weapon_upgrade_triggers: Vec::new(),
        armor: fixture_armor(),
        damage_fx: Vec::new(),
        damaged_sound: String::new(),
        really_damaged_sound: String::new(),
        fear_sound: String::new(),
        supply: fixture_supply(kind),
        geometry: fixture_geometry(!kind.is_building()),
        geometry_bounds: fixture_bounds(!kind.is_building()),

        occlusion_delay: 90,
        fence_width: 0.0,

        placement_angle: 0.0,
        preferred_height: 0.0,
        chinook: None,
        movement_surface: super::MovementSurface::Ground,
        crush: fixture_crush(!kind.is_building()),
        group_kind: fixture_group(kind),
        buildable_objects: vec!["Fixture".into()],
        location_weapons: 0,
        production: fixture_production(kind),
        additional_production: Vec::new(),
        production_queue_limit: 9,
        production_disabled_types: 1 << 3,
        production_doors: parking::DoorRules::NONE,
        factory_bib: FactoryBib::NONE,
        energy: 0,
    }
}

fn register_fixture_updates(unit: &mut UnitType) {
    if unit.kind == Kind::SupplyCenter {
        register_behavior(unit, "SupplyCenterCreate", 8);
        register_update(unit, "SupplyCenterDockUpdate");
    }
    let family = match unit.ai.update {
        UnitAiUpdate::Worker => "WorkerAIUpdate",
        UnitAiUpdate::Dozer => "DozerAIUpdate",
        UnitAiUpdate::SupplyTruck => "SupplyTruckAIUpdate",
        _ => "AIUpdateInterface",
    };
    register_update(unit, family);
    if unit.production.is_some() {
        register_update(unit, "ProductionUpdate");
    }
    if unit.behavior.production_exit.is_some() {
        register_update(unit, "DefaultProductionExitUpdate");
    }
}

fn fixture_behavior(kind: Kind) -> BehaviorData {
    BehaviorData {
        float_updates: Vec::new(),
        particle_uplinks: Vec::new(),
        ocl_powers: Vec::new(),
        power_weapons: Vec::new(),
        cash_hack_powers: Vec::new(),
        spy_vision_powers: Vec::new(),
        nuclear_launcher: None,
        special_power_completions: Vec::new(),
        weapon_bonuses: Vec::new(),
        leaflet_drops: Vec::new(),
        smart_bombs: Vec::new(),
        emp: None,
        neutron_missile: None,
        gps_scramblers: Vec::new(),
        dynamic_shroud: Vec::new(),
        create_object_die: Vec::new(),
        eject_pilots: Vec::new(),
        bridges: Vec::new(),
        neutron_blast: Vec::new(),
        bone_fx: Vec::new(),
        damage_transitions: Vec::new(),
        command_button_hunts: Vec::new(),
        mine_generators: Vec::new(),
        minefields: Vec::new(),
        hijackers: Vec::new(),
        sticky_bombs: Vec::new(),
        special_abilities: Vec::new(),
        assisted_targeting: Vec::new(),
        mobs: Vec::new(),
        spawns: Vec::new(),
        spawn_exits: Vec::new(),
        slaves: Vec::new(),
        prone: Vec::new(),
        supply_crippling: Vec::new(),
        toppling: Vec::new(),
        granted_sciences: Vec::new(),
        lock_weapons: Vec::new(),
        object_creation: Vec::new(),
        auto_find_healing: Vec::new(),
        lifetimes: Vec::new(),
        deletions: Vec::new(),
        height_die: Vec::new(),
        ocl_update: None,
        spy_vision: Vec::new(),
        radar_updates: Vec::new(),
        radar_upgrades: Vec::new(),
        radar_grants: Vec::new(),
        money_crate: None,
        veterancy_crates: Vec::new(),
        unit_crates: Vec::new(),
        pilot_find_vehicle: Vec::new(),
        stealth: None,
        detectors: Vec::new(),
        flammable: Vec::new(),
        fire_spread: Vec::new(),
        death_weapons: Vec::new(),
        instant_death: Vec::new(),
        death_fx: Vec::new(),
        crush_die: Vec::new(),
        upgrade_die: Vec::new(),
        destroy_die: Vec::new(),
        car_bomb_converter: None,
        sabotage: Vec::new(),
        drone_upgrades: Vec::new(),
        point_defense: Vec::new(),
        countermeasures: Vec::new(),
        bunker_busters: Vec::new(),
        cleanup: Vec::new(),
        cleanup_area: Vec::new(),
        fire_weapons: Vec::new(),
        collision_weapons: Vec::new(),
        damage_weapons: Vec::new(),
        firestorms: Vec::new(),
        contamination: Vec::new(),
        poisoned: Vec::new(),
        attachments: Vec::new(),
        replacement_names: Vec::new(),
        sub_object_upgrades: Vec::new(),
        propaganda: None,
        horde: None,
        hacking: None,
        production_exit: fixture_production_exit(kind),
    }
}

// These synthetic templates explicitly use ActiveBody, never SHRUBBERY or
// CAN_BE_REPULSED. `armed` is the same authored weapon presence as fixture_weapon.
pub(super) fn fixture_update_helpers(armed: bool) -> Vec<module_updates::ModuleRegistration> {
    use module_updates::{Helper, ModuleRegistration};
    let mut helpers = vec![
        Helper::StateMachine,
        Helper::StatusDamage,
        Helper::SubdualDamage,
        Helper::Defection,
    ];
    if armed {
        helpers.extend([
            Helper::WeaponStatus,
            Helper::FiringTracker,
            Helper::TemporaryWeaponBonus,
        ]);
    }
    helpers
        .into_iter()
        .map(ModuleRegistration::Helper)
        .collect()
}

fn fixture_bounds(mobile: bool) -> GeometryBounds {
    GeometryBounds {
        center_height: 5.0,
        sphere_radius: if mobile { 5.0 } else { 25.0 },
        max_height: 10.0,
    }
}

fn fixture_build_rules() -> BuildRules {
    BuildRules {
        status: Buildable::Yes,
        objects: Vec::new(),
        sciences: Vec::new(),
        limit: TypeLimit::Count(0),
        linked_limit: None,
    }
}

fn fixture_maintenance(kind: Kind) -> MaintenanceRules {
    let mut rules = MaintenanceRules::none();
    rules.healing_kind_flags = fixture_healing_kind(kind);
    rules
}

fn fixture_ai(faction: Faction, kind: Kind) -> UnitAi {
    UnitAi {
        update: match kind {
            Kind::Builder if faction == Faction::Gla => UnitAiUpdate::Worker,
            Kind::Builder => UnitAiUpdate::Dozer,
            Kind::Harvester => UnitAiUpdate::SupplyTruck,
            _ => UnitAiUpdate::Ordinary,
        },
        vision_range: 150.0,
        acquisition: UnitAi::IDLE,
        ..UnitAi::default()
    }
}

const fn fixture_healing_kind(kind: Kind) -> u8 {
    match kind {
        Kind::Infantry | Kind::Builder => 1,
        _ if !kind.is_building() => 2,
        _ => 0,
    }
}

fn fixture_production_exit(kind: Kind) -> Option<ProductionExit> {
    kind.is_building().then_some(ProductionExit {
        temporary_stealth_frames: 0,
        use_spawn_rally_point: false,
        create: [0.0, 0.0, 0.0],
        rally: [35.0, 0.0, 0.0],
        snap_rally: false,
        extend_rally: true,
        queue: None,
    })
}

fn fixture_production(kind: Kind) -> Option<Vec<(String, u32)>> {
    matches!(
        kind,
        Kind::CommandCenter | Kind::SupplyCenter | Kind::Barracks | Kind::Factory
    )
    .then(Vec::new)
}

const fn fixture_armor() -> [f32; crate::skirmish::DAMAGE_TYPE_COUNT] {
    let mut armor = [1.0; crate::skirmish::DAMAGE_TYPE_COUNT];
    armor[DamageType::HazardCleanup as usize] = 0.0;
    armor
}

const fn fixture_crush(mobile: bool) -> CrushRules {
    CrushRules {
        crusher_level: 0,
        crushable_level: 255,
        squish_module: None,
        physics_module: if mobile { Some(0) } else { None },
        hijacker: false,
    }
}

fn fixture_supply(kind: Kind) -> supply::CollectorRules {
    supply::CollectorRules {
        capacity: u32::from(kind == Kind::Builder),
        depleted_voice: String::new(),
        warehouse: None,
        scan_distance: 700.0,
        dock: fixture_dock(kind),
        gather_seconds: 0.15,
        dropoff_seconds: 0.15,
    }
}

fn fixture_dock(kind: Kind) -> Option<SupplyDock> {
    (kind == Kind::SupplyCenter).then_some(SupplyDock {
        number_approaches: -1,
        approach_bones: 0,
        temporary_stealth_frames: 0,
        approaches: Vec::new(),
        enter: None,
        action: None,
        exit: None,
        allows_passthrough: false,
    })
}

const fn fixture_group(kind: Kind) -> GroupKind {
    match kind {
        Kind::Infantry | Kind::Builder => GroupKind::Infantry,
        other if !other.is_building() => GroupKind::Vehicle,
        _ => GroupKind::Other,
    }
}

fn fixture_geometry(mobile: bool) -> crate::collision_geometry::Geometry {
    crate::collision_geometry::Geometry {
        shape: crate::collision_geometry::Shape::Cylinder,
        is_small: mobile,
        major: if mobile { 5.0 } else { 25.0 },
        minor: if mobile { 5.0 } else { 25.0 },
        height: 10.0,
    }
}

fn fixture_kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Infantry | Kind::Builder => "INFANTRY",
        _ if !kind.is_building() => "VEHICLE",
        _ => "STRUCTURE",
    }
}

fn fixture_weapon(armed: bool) -> WeaponRules {
    WeaponRules {
        damage: if armed { 60.0 } else { 0.0 },
        range: if armed { 150.0 } else { 0.0 },
        delay: if armed { 2.0 } else { 0.0 },
        speed: if armed { 600.0 } else { 0.0 },
        ..WeaponRules::unarmed()
    }
}

fn fixture_locomotor(mobile: bool) -> Locomotor {
    Locomotor {
        move_priority: 2,
        wander_length: mobile.then_some(1.0),
        wander_about_point_radius: 0.0,
        wander_width: 0.0,
        stick_to_ground: false,
        friction_when_airborne: false,
        works_when_dead: false,
        flight: None,
        legal_surfaces: 1,
        airborne_targeting_height: 2_147_483_648.0,
        ground: None,
        speed_damaged: if mobile { 30.0 } else { 0.0 },
        turn_rate: if mobile { PI * STEP_SECONDS } else { 0.0 },
        turn_rate_damaged: if mobile { PI * STEP_SECONDS } else { 0.0 },
        turn_pivot_offset: 0.0,
        damage_health_threshold: 0.35,
    }
}

pub(super) fn game() -> Skirmish {
    let kinds = [
        Kind::CommandCenter,
        Kind::Builder,
        Kind::SupplyCenter,
        Kind::Barracks,
        Kind::Factory,
        Kind::Infantry,
        Kind::Tank,
    ];
    let catalog = kinds
        .into_iter()
        .map(|kind| fixture_type(Faction::Gla, kind))
        .collect();
    let mut game = Skirmish::new(
        crate::terrain::TerrainMap::classify(80, 60, [], []).unwrap(),
        catalog,
        Faction::Gla,
        Faction::Gla,
        EconomyRules {
            allowed_build_height_variation: 0.0,
            min_build_edge_distance: 0.0,
            starting_cash: 10_000,
            supply_value: 75,
            supply_build_border: 20.0,
            low_energy_penalty_modifier: 1.0,
            min_low_energy_production_speed: 0.2,
            max_low_energy_production_speed: 0.5,
        },
        AiRules {
            guard_inner_human: 1.0,
            guard_outer_human: 1.0,
            guard_inner_ai: 1.0,
            guard_outer_ai: 1.0,
            guard_chase_frames: 300,
            ..AiRules::default()
        },
        MapLayout {
            ambient: Vec::new(),
            model_environment: crate::skirmish::ModelEnvironment::default(),
            height_map: None,
            map_sides: Vec::new(),
            map_teams: Vec::new(),
            map_build_lists: Vec::new(),
            map_template_order: Vec::new(),
            scripts: Vec::new(),
            fences: Vec::new(),
            obstacle_teams: Vec::new(),
            world_objects: Vec::new(),
            world_object_order: Vec::new(),
            obstacle_objects: Vec::new(),
            obstacle_order: Vec::new(),
            partition_cell_size: 40.0,
            random_seed: 1,
            regular_bridges: Vec::new(),
            neutral_objects: Vec::new(),
            starts: vec![
                PlayerStart {
                    position: [185.0, 305.0],
                    rally: None,
                },
                PlayerStart {
                    position: [615.0, 305.0],
                    rally: None,
                },
            ],
            supplies: Vec::new(),
            obstacles: Vec::new(),
        },
    )
    .unwrap();
    for position in [[185.0, 175.0], [615.0, 175.0]] {
        fixture_warehouse(&mut game, position, 16.0, 400, false);
    }
    game.update_visibility();
    game
}

pub(super) fn ground_game() -> Skirmish {
    let mut game = game();
    for unit in &mut game.catalog {
        let appearance = match unit.kind {
            Kind::Infantry | Kind::Builder => locomotor::GroundAppearance::Legs,
            Kind::Tank => locomotor::GroundAppearance::Treads,
            _ => continue,
        };
        unit.locomotor.ground = Some(ground_movement::tests::ground_rules(appearance));
    }
    game
}

pub(super) fn install_supply_exit(unit: &mut UnitType) {
    for module in &mut unit.behavior_modules {
        if module.family == "DefaultProductionExitUpdate" {
            module.family = "SupplyCenterProductionExitUpdate".into();
        }
    }
    for module in &mut unit.update_modules {
        if let module_updates::ModuleRegistration::Behavior { family, .. } = module
            && family == "DefaultProductionExitUpdate"
        {
            *family = "SupplyCenterProductionExitUpdate".into();
        }
    }
    unit.behavior.production_exit.as_mut().unwrap().extend_rally = false;
}

fn install_supply_collector_spawn(game: &mut Skirmish) {
    let worker = game.type_for(0, Kind::Builder).unwrap();
    let depot = game.type_for(0, Kind::SupplyCenter).unwrap();
    install_supply_exit(&mut game.catalog[depot]);
    game.catalog[worker].name = "FixtureWorker".into();
    game.catalog[depot].behavior.spawns.push(spawn::Rules {
        templates: vec!["FixtureWorker".into()],
        count: 1,
        replace_frames: 0,
        flags: spawn::Rules::ONE_SHOT | spawn::Rules::FREE_WILL,
        initial_burst: 0,
        conditions: death_conditions(),
    });
    register_update(&mut game.catalog[depot], "SpawnBehavior");
    game.catalog[depot]
        .behavior_modules
        .last_mut()
        .unwrap()
        .interfaces |= 6;
}

// AIInternalMoveToState exits at the locomotor's CloseEnoughDist, before
// reaching the exact final node. The authored waypoints retain full precision.
fn assert_ground_arrival(game: &Skirmish, id: usize, goal: [f32; 2]) {
    let actor = &game.entities[id];
    let locomotor = actor.active_locomotor(&game.catalog[actor.type_index]);
    let close = locomotor
        .ground
        .as_ref()
        .expect("ground locomotor")
        .close_enough;
    assert!(
        distance_squared(actor.position, goal) < close * close,
        "ground actor {id} at {:?} expected within {close} of {goal:?}",
        actor.position
    );
}

pub(in crate::skirmish) fn fixture_warehouse(
    game: &mut Skirmish,
    position: [f32; 2],
    radius: f32,
    boxes: u32,
    delete_when_empty: bool,
) -> usize {
    let mut unit = fixture_type(Faction::Civilian, Kind::TechBuilding);
    unit.name = format!("Warehouse{}", game.catalog.len());
    unit.kind_of = vec!["SUPPLY_SOURCE".into(), "IMMOBILE".into()];
    unit.geometry.major = radius;
    unit.geometry.minor = radius;
    unit.geometry_bounds.sphere_radius = radius;
    unit.supply.warehouse = Some(supply::WarehouseRules {
        starting_boxes: boxes,
        delete_when_empty,
    });
    unit.supply.dock = Some(SupplyDock {
        number_approaches: -1,
        approach_bones: 0,
        temporary_stealth_frames: 0,
        approaches: Vec::new(),
        enter: None,
        action: None,
        exit: None,
        allows_passthrough: true,
    });
    unit.behavior_modules.clear();
    unit.update_modules.clear();
    register_behavior(&mut unit, "SupplyWarehouseCreate", 8);
    register_update(&mut unit, "SupplyWarehouseDockUpdate");
    let name = unit.name.clone();
    game.catalog.push(unit);
    let neutral = game.layout.neutral_objects.len();
    game.layout.neutral_objects.push(NeutralObject {
        time: None,
        weather: None,
        enabled: None,
        powered: None,
        unsellable: None,
        initial_health: None,
        attitude: None,
        recruitable: None,
        original_team: "team".into(),
        script_name: None,
        name,
        position: [position[0], position[1], 0.0],
        angle: 0.0,
        script_targetable: false,
        indestructible: false,
        selectable: None,
    });
    game.layout.supplies.push(neutral);
    game.spawn_neutral_object(neutral, false).unwrap();
    game.supplies.len() - 1
}

fn progression_game() -> Skirmish {
    let mut game = game();
    for unit in &mut game.catalog {
        unit.ai.acquisition &= !crate::skirmish::UnitAi::IDLE;
        unit.progression.skill_point_value = [800; 4];
        unit.progression.vehicle = unit.kind == Kind::Tank;
        unit.progression.cash_hack_target = unit.kind == Kind::SupplyCenter;
    }
    game.catalog[0].progression.powers = vec!["Repair".to_owned(), "Hack".to_owned()];
    game.catalog[0].progression.cash_bounties =
        vec![("Bounty1".to_owned(), 0.05), ("Bounty2".to_owned(), 0.2)];
    let science = |name: &str, prerequisites: &[&str], cost| Science {
        name: name.to_owned(),
        prerequisites: prerequisites
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        cost,
    };
    game.configure_progression(ProgressionRules {
        multiplayer_colors: crate::skirmish::tests::original_multiplayer_colors(),
        ranks: [0, 800, 1500, 2500, 5000]
            .into_iter()
            .enumerate()
            .map(|(index, skill_points)| Rank {
                skill_points,
                science_points: if index == 4 { 3 } else { 1 },
                sciences: vec![format!("Rank{}", index + 1)],
            })
            .collect(),
        sciences: vec![
            science("Faction", &[], 0),
            science("OtherFaction", &[], 0),
            science("Rank1", &[], 0),
            science("Rank2", &[], 0),
            science("Rank3", &[], 0),
            science("Rank4", &[], 0),
            science("Rank5", &[], 0),
            science("Repair1", &["Rank3"], 1),
            science("Repair2", &["Repair1"], 1),
            science("Hack1", &["Rank3", "Faction"], 1),
            science("Hack2", &["Hack1"], 1),
            science("Bounty1", &["Rank3", "Faction"], 1),
            science("Bounty2", &["Bounty1"], 1),
            science("WrongFaction", &["OtherFaction"], 1),
        ],
        factions: vec![FactionProgression {
            side: "GLA".into(),
            preferred_color: 0xff00_ff00,
            playable_side: true,
            faction: Faction::Gla,
            intrinsic_points: 0,
            intrinsic_sciences: vec!["Faction".to_owned()],
        }],
        powers: vec![
            PowerDefinition {
                name: "Repair".to_owned(),
                required_science: "Repair1".to_owned(),
                reload_frames: 7200,
                effect: PowerEffect::EmergencyRepair {
                    burst: RepairBurst {
                        amount: 100.0,
                        radius: 100.0,
                        delay_frames: 1,
                    },
                    upgrades: vec![(
                        "Repair2".to_owned(),
                        RepairBurst {
                            amount: 200.0,
                            radius: 100.0,
                            delay_frames: 1,
                        },
                    )],
                },
            },
            PowerDefinition {
                name: "Hack".to_owned(),
                required_science: "Hack1".to_owned(),
                reload_frames: 7200,
                effect: PowerEffect::CashHack {
                    amount: 1000,
                    upgrades: vec![("Hack2".to_owned(), 2000)],
                },
            },
        ],
    })
    .unwrap();
    game
}

fn weapon_kill(game: &mut Skirmish, source: usize, victim: usize) {
    let amount = game.entities[victim].health;
    weapon_hit(game, source, victim, amount);
    game.step();
}

fn weapon_hit(game: &mut Skirmish, source: usize, victim: usize, amount: f32) {
    let kind = game.entities[source].type_index;
    let previous = game.catalog[kind].weapon.damage;
    game.catalog[kind].weapon.damage = amount;
    let position = game.target_center(victim);
    game.deal_bound_weapon_damage(
        source,
        crate::skirmish::WeaponBinding {
            type_index: game.entities[source].type_index,
            weapon_index: 0,
            weapon_slot: game.entities[source].weapon_slot(),
        },
        Some(victim),
        position,
        1.0,
    );
    game.catalog[kind].weapon.damage = previous;
}

fn promote_player(game: &mut Skirmish) {
    let infantry = game.type_for(1, Kind::Infantry).unwrap();
    for _ in 0..2 {
        let victim = game.spawn(infantry, 1, [450.0, 100.0], true);
        weapon_kill(game, 1, victim);
    }
    assert_eq!(game.players[0].rank, 3);
}

fn fixture_scoring(kind: Kind) -> SourceScoring {
    SourceScoring {
        create: true,
        destroy: true,
        victory: kind.is_building(),
    }
}

pub(super) fn register_behavior(unit: &mut UnitType, family: &str, interfaces: u32) {
    use super::module_updates::{BehaviorRegistration, ModuleSource};
    unit.behavior_modules.push(BehaviorRegistration {
        family: family.into(),
        tag: format!("TestModule{}", unit.behavior_modules.len()),
        interfaces,
        upgrade: crate::skirmish::module_updates::UpgradeData::none(),
        source: ModuleSource {
            path: "test.ini".into(),
            origin: "explicit callback fixture".into(),
            line: 1,
        },
    });
}

pub(super) fn register_update(unit: &mut UnitType, family: &str) {
    use super::module_updates::{ModuleRegistration, ModuleSource};
    let interfaces = match family {
        "AutoHealBehavior" | "FireWeaponWhenDamagedBehavior" => 0x0085,
        "CountermeasuresBehavior" | "SpyVisionUpdate" => 0x0081,
        "ProductionUpdate" => 0x0003,
        "BridgeBehavior" => 0x0007,
        "PhysicsBehavior" => 0x0011,
        "TunnelContain" | "CaveContain" => 0x005f,
        "OpenContain"
        | "ParachuteContain"
        | "HealContain"
        | "TransportContain"
        | "GarrisonContain"
        | "InternetHackContain"
        | "HelixContain"
        | "OverlordContain" => 0x0057,
        "BaseRegenerateUpdate"
        | "FlammableUpdate"
        | "PoisonedBehavior"
        | "SupplyWarehouseCripplingBehavior" => 0x0005,
        _ => 0x0001,
    };
    register_behavior(unit, family, interfaces);
    let module = unit.behavior_modules.last().unwrap();
    unit.update_modules.push(ModuleRegistration::Behavior {
        family: family.into(),
        tag: module.tag.clone(),
        source: ModuleSource {
            path: "test.ini".into(),
            origin: "explicit callback fixture".into(),
            line: 1,
        },
    });
}

pub(super) fn self_heal(amount: f32, delay: u32, damage_delay: u32, triggers: &[&str]) -> AutoHeal {
    AutoHeal {
        amount,
        delay,
        damage_delay,
        starts_active: false,
        triggers: triggers.iter().map(|name| (*name).into()).collect(),
        conflicts: Vec::new(),
        requires_all: false,
        targets: crate::skirmish::AutoHealTargets {
            radius: 0.0,
            affects_whole_player: false,
            kinds: None,
            forbidden: Vec::new(),
            skip_self: false,
        },
        single_burst: false,
    }
}

/// A native source field template for tests which author custom numeric field values.
/// Actual Body/helpers/FireWeapon/Lifetime/DIE declarations match System.ini's field envelope.
fn native_fixture_bounds(geometry: &crate::collision_geometry::Geometry) -> GeometryBounds {
    // GeometryInfo::calcBoundingStuff derives the center and sphere from the authored
    // geometry; the generic Vehicle fixture's ten-unit bounds do not apply.
    let half_height = geometry.height * 0.5;
    match geometry.shape {
        crate::collision_geometry::Shape::Sphere => GeometryBounds {
            center_height: 0.0,
            sphere_radius: geometry.major,
            max_height: geometry.major,
        },
        crate::collision_geometry::Shape::Cylinder => GeometryBounds {
            center_height: half_height,
            sphere_radius: half_height.max(geometry.major),
            max_height: geometry.height,
        },
        crate::collision_geometry::Shape::Box => {
            let major_squared = geometry.major * geometry.major;
            let minor_squared = geometry.minor * geometry.minor;
            let height_squared = half_height * half_height;
            GeometryBounds {
                center_height: half_height,
                sphere_radius: ((major_squared + minor_squared) + height_squared).sqrt(),
                max_height: geometry.height,
            }
        }
    }
}

pub(super) fn native_hazard_fixture(
    game: &mut Skirmish,
    launcher: usize,
    origin: hazards::Origin,
) -> usize {
    let rules = game.catalog[launcher]
        .hazard_rules(origin)
        .expect("authored test hazard");
    if let Some(index) = game.catalog.iter().position(|unit| unit.name == rules.name) {
        return index;
    }
    let mut unit = fixture_type(Faction::Civilian, Kind::Effect);
    unit.name = rules.name.clone();
    unit.kind_of = [
        "IMMOBILE",
        "CLEANUP_HAZARD",
        "STICK_TO_TERRAIN_SLOPE",
        "INERT",
        "NO_COLLIDE",
    ]
    .map(str::to_owned)
    .to_vec();
    unit.kind_of.push("NO_COLLIDE".into());
    unit.initial_health = rules.health;
    unit.max_health = rules.health;
    unit.geometry = crate::collision_geometry::Geometry {
        shape: rules.geometry.shape,
        is_small: rules.geometry.is_small,
        major: rules.geometry.major,
        minor: rules.geometry.minor,
        height: rules.geometry.height,
    };
    unit.geometry_bounds = native_fixture_bounds(&unit.geometry);
    unit.armor.fill(0.0);
    unit.armor[DamageType::Unresistable as usize] = 1.0;
    unit.armor[DamageType::HazardCleanup as usize] = 1.0;
    unit.behavior.lifetimes = vec![[rules.lifetime; 2]];
    unit.weapon = WeaponRules::unarmed();
    unit.ai = UnitAi::default();
    let mut pulse = WeaponRules::unarmed();
    pulse.name = "NativeTestPoisonPulse".into();
    pulse.damage = rules.damage;
    pulse.damage_type = DamageType::Poison;
    pulse.death_type = rules.death_type;
    pulse.delay = progression::integer_real(rules.interval) * (1.0 / 30.0);
    pulse.range = 15.0;
    pulse.min_range = 10.0;
    pulse.area = Some(AreaDamage {
        at_source: false,
        primary_radius: rules.radius,
        secondary_radius: 0.0,
        secondary_damage: 0.0,
        affects: 1 | 2 | 4 | 64,
    });
    let mut core = WeaponRules::unarmed();
    core.name = "HazardFieldCoreWeapon".into();
    core.damage = rules.core_damage;
    core.damage_type = DamageType::HazardCleanup;
    core.delay = 1.0 / 30.0;
    core.clip_size = 1;
    core.reload_seconds = 100.0;
    core.range = 15.0;
    core.area = Some(AreaDamage {
        at_source: false,
        primary_radius: rules.core_radius,
        secondary_radius: 0.0,
        secondary_damage: 0.0,
        affects: 1 | 2 | 4,
    });
    unit.behavior.fire_weapons = vec![
        fire::weapon_update::Rules {
            weapon: Some(pulse),
            initial_delay: 0,
            exclusive_delay: 0,
        },
        fire::weapon_update::Rules {
            weapon: Some(core),
            initial_delay: 0,
            exclusive_delay: 0,
        },
    ];
    unit.behavior.destroy_die.push(death_conditions());
    unit.behavior.death_fx.push(death_fx(&rules.death_fx));
    register_hazard_modules(&mut unit);
    let index = game.catalog.len();
    game.catalog.push(unit);
    index
}

fn register_hazard_modules(unit: &mut UnitType) {
    use module_updates::{BehaviorRegistration, Helper, ModuleRegistration, ModuleSource};
    unit.update_modules = [
        Helper::StateMachine,
        Helper::StatusDamage,
        Helper::SubdualDamage,
        Helper::Defection,
    ]
    .into_iter()
    .map(ModuleRegistration::Helper)
    .collect();
    for (family, tag, interfaces) in [
        ("ActiveBody", "ModuleTag_02", 32),
        ("FireWeaponUpdate", "ModuleTag_03", 1),
        ("LifetimeUpdate", "ModuleTag_04", 1),
        ("FireWeaponUpdate", "ModuleTag_05", 1),
        ("DestroyDie", "ModuleTag_06", 2),
        ("FXListDie", "ModuleTag_07", 0x82),
    ] {
        let source = || ModuleSource {
            path: "Data/INI/Object/System.ini".into(),
            origin: "source field envelope with authored test numeric overrides".into(),
            line: 1823,
        };
        unit.behavior_modules.push(BehaviorRegistration {
            family: family.into(),
            tag: tag.into(),
            interfaces,
            upgrade: crate::skirmish::module_updates::UpgradeData::none(),
            source: source(),
        });
        if interfaces & 1 != 0 {
            unit.update_modules.push(ModuleRegistration::Behavior {
                family: family.into(),
                tag: tag.into(),
                source: source(),
            });
        }
    }
}

pub(super) fn poison_damage_fixture(game: &mut Skirmish, type_index: usize) {
    use module_updates::{BehaviorRegistration, ModuleRegistration, ModuleSource};
    for ordinal in 0..game.catalog[type_index].behavior.poisoned.len() {
        let tag = game.catalog[type_index]
            .update_modules
            .iter()
            .filter_map(|entry| match entry {
                ModuleRegistration::Behavior { family, tag, .. }
                    if family == "PoisonedBehavior" =>
                {
                    Some(tag.clone())
                }
                _ => None,
            })
            .nth(ordinal)
            .unwrap_or_else(|| format!("PoisonDamageFixture{ordinal}"));
        let source = || ModuleSource {
            path: "PoisonedBehavior.cpp".into(),
            origin: "source poison damage interface fixture".into(),
            line: 105,
        };
        if !game.catalog[type_index]
            .behavior_modules
            .iter()
            .any(|module| module.tag == tag)
        {
            game.catalog[type_index]
                .behavior_modules
                .push(BehaviorRegistration {
                    family: "PoisonedBehavior".into(),
                    tag: tag.clone(),
                    interfaces: 5,
                    upgrade: crate::skirmish::module_updates::UpgradeData::none(),
                    source: source(),
                });
        }
        let count = game.catalog[type_index].update_modules.iter().filter(|entry| matches!(entry, ModuleRegistration::Behavior { family, .. } if family == "PoisonedBehavior")).count();
        if count <= ordinal {
            game.catalog[type_index]
                .update_modules
                .push(ModuleRegistration::Behavior {
                    family: "PoisonedBehavior".into(),
                    tag,
                    source: source(),
                });
        }
    }
}

pub(super) fn death_conditions() -> death_callbacks::Conditions {
    death_callbacks::Conditions {
        death_mask: u32::MAX,
        veterancy_mask: 15,
        exempt_status: 0,
        required_status: 0,
    }
}

pub(super) fn death_fx(effect: &str) -> death_callbacks::FxRules {
    death_callbacks::FxRules {
        conditions: death_conditions(),
        effect: effect.into(),
        orient_to_object: true,
        starts_active: true,
        triggers: Vec::new(),
        conflicts: Vec::new(),
        requires_all: false,
        removals: Vec::new(),
        upgrade_fx: String::new(),
    }
}

// Authored RadarUpgrade fixture: register before spawning to exercise its constructor.
pub(super) fn radar_upgrade(unit: &mut UnitType, name: &str, granted: bool, disable_proof: bool) {
    unit.behavior
        .radar_upgrades
        .push(super::radar_update::Upgrade {
            triggers: vec![name.into()],
            conflicts: Vec::new(),
            requires_all: false,
            disable_proof,
        });
    register_behavior(unit, "RadarUpgrade", 0x0080);
    unit.behavior_modules
        .last_mut()
        .unwrap()
        .upgrade
        .triggers
        .push(name.into());
    if granted {
        unit.behavior.radar_grants.push(super::radar_update::Grant {
            name: Some(name.into()),
            academy_radar: false,
            player: false,
            on_created: true,
        });
        register_behavior(unit, "GrantUpgradeCreate", 0x0008);
    }
}

// Exact original INIZH.big multiplayer.ini palette in authored declaration order.
pub(super) fn original_multiplayer_colors() -> Vec<u32> {
    vec![
        0xffdd_e20d,
        0xffff_0000,
        0xff43_68fe,
        0xff3e_d12e,
        0xffff_a019,
        0xff32_d7e6,
        0xff96_00c8,
        0xffff_96ff,
    ]
}
