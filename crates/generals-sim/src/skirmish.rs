//! Playtest skirmish adapter using installed stats and selected source update rules.
//!
//! Source baseline: `SuperHackers` 2bfaea60b3b9d5a798a0d0a1aff7ea61b6cee3ed.
//! Grid routes and straight projectile travel remain incomplete translations.
//! The represented computer player reads original skirmish scripts and `AIData`.
use std::collections::VecDeque;

use crate::{Cell, Grid};

// Stable public paths keep serialization clients and gameplay callers independent
// of the internal ownership of each behavior.
mod orders;
pub use orders::command_button_hunt;
use orders::{ai, ai_dispatch, ai_goals, ai_repair, builder_disarm, group};
mod navigation;
pub use navigation::terrain_movement;
use navigation::{
    blocking, ground_movement, locomotor, movement, occupancy, partition, path_following,
    path_service,
};
mod armament;
pub use armament::{
    bunker_buster, countermeasures, death_weapons, defenses, laser_update, point_defense,
    projectile_stream, smart_bomb, turret, weapon_bonus_update,
};
use armament::{combat, crushing, damage, firing, force_event, projectiles, weapons};
mod aviation;
pub use aviation::{
    aircraft, aircraft_death, chinook, deliver_payload, eject_pilot, flight, helicopter_death,
    parachute, parking, pilot_find_vehicle,
};
mod abilities;
use abilities::sneak_attack;
pub use abilities::{
    battle_plan, cash_hack, emp, gps_scrambler, hacker_disable, helix, laser_lock, leaflet_drop,
    microwave, neutron_blast, neutron_missile, nuclear_launcher, particle_uplink, power_ocl,
    sabotage, special_ability, special_power, special_power_completion, spectre, spy_vision,
    spy_vision_power, sticky_bomb,
};
mod production;
use production::{economy, maintenance, neutral_tech, production_exit, rubble};
pub use production::{fake_buildings, income, supply, supply_crippling};
mod lifecycle;
pub use lifecycle::{
    auto_find_healing, create_object_die, death_callbacks, death_lifecycle, height_die, hive_body,
    instant_death, object_creation, physical_ocl, spawn, structure_death, toppling,
};
use lifecycle::{behavior_instances, body_geometry, healing, object_helpers, object_state};
mod units;
use units::{assault_transport, tunnel};
pub use units::{
    battle_bus, car_bombs, combat_bike, containment, crew, deployment, drones, hijacker, horde,
    overlord, stealth,
};
mod environment;
use environment::bridges;
pub use environment::{
    bridge_behavior, cleanup, contamination, demo_trap, fire, hazards, map_ambient, map_crates,
    minefield, railroad, salvage, unit_crate, veterancy_crate,
};
mod players;
use players::{academy, progression, results, team_membership, veterancy};
pub use players::{cash_bounty, dynamic_shroud, radar_update, reinforcement_timer, visibility};
mod feedback;
use feedback::model_flags;
pub use feedback::{
    advisor, body_particles, bone_fx, model_bones, object_fx, object_sounds, radius_decal,
    sound_callbacks,
};

mod admission;
mod frame;
mod match_setup;
use admission::{validate_catalog, validate_layout};
use match_setup::new_player;

pub mod persistence;
pub use defenses::AssistedTargeting;
pub mod diagnostics;
pub use ai_dispatch::dozer::Feedback as DozerFeedback;
pub use combat::damage_fx;
pub use damage::AreaDamage;
pub use economy::{MoneyDepositEvent, ProductionTooltipStatus};
pub use firing::ContinuousFire;
pub use firing::WeaponBinding;
pub use healing::{AutoHeal, AutoHealTargets};
pub use maintenance::{
    ArmorUpgrade, AutoDepositUpgradeLookup, CaptureEffect, CaptureEvent, ConditionUpgrade,
    DepositBoost, DepositEvent, DepositRules, ExperienceUpgrade, HealthUpgrade, HoleExposure,
    IdleRepair, MaintenanceRules, MaxHealthChange, MovementUpgrade, OverchargeEvent,
    OverchargeRules, PowerUpgrade, RebuildRules, Regeneration, Research, ResearchEvent,
    SubObjectOverride, SubObjectUpgrade, SupplyBoost, WeaponUpgrade,
};
pub use sneak_attack::PlacementFailure;
pub use weapons::{
    ClipReload, ConditionalWeapon, Prefire, WeaponProjectile, WeaponRules, WeaponSetRules,
    WeaponTemplateSet,
};
pub mod map_scripts;
mod shell;
pub use combat::targeting::Result as CanAttackResult;
pub use locomotor::set as locomotor_set;
pub use locomotor::{GroundAppearance, GroundRules, Locomotor, LocomotorSets, LocomotorVariant};
pub use model_flags::ModelFlags;
pub use neutral_tech::{NeutralTechRules, ProductionCostModifier, RepairDock, TechBuildingRules};
pub use projectiles::{
    ClearBuilding, FlightRules, LaunchTransform, MissileRetirement, MissileRules,
    ProjectilePhysics, ShellContact, ShellRules, ShellSpeedScale, TerrainHeights, ThrustRules,
    WeaponMotion,
};
pub mod module_updates;
mod opponent;
pub use academy::AcademyEvent;
pub use opponent::{
    AiArea, AiBuilding, AiCall, AiParameter, AiScript, AiScriptGroup, AiTeam, AiTeamUnit,
    AiWaypoint, OpponentDifficulty, OpponentFaction, OpponentMap, OpponentRules, WaypointRules,
};
pub use production_exit::FactoryBib;
pub use progression::{
    FactionProgression, PowerDefinition, PowerEffect, PowerTarget, ProgressionRules, Rank,
    RepairBurst, Science, UnitProgression,
};
pub use results::ScoreKeeper;
pub use rubble::ConstructionClear;
mod setup;
mod startup;
pub use bridges::RegularBridge;
pub use setup::{
    NeutralObject, PlayerSlot, ResolvedSlots, resolve_player_slots,
    resolve_player_slots_from_factions,
};
pub use veterancy::{PromotionEvent, StartingVeterancy, VeterancyRules};
#[cfg(test)]
mod drawable_lifecycle_tests {
    use super::{Faction, Kind, WeaponFxEvent, tests};

    #[test]
    fn normal_map_factory_is_logic_valid_and_failed_reset_restores_external_creation_context() {
        let mut game = tests::game();
        let creations: Vec<_> = game
            .presentation
            .weapon_fx
            .iter()
            .filter_map(|event| match event {
                WeaponFxEvent::DrawableCreated { validate_logic, .. } => Some(*validate_logic),
                _ => None,
            })
            .collect();
        assert!(creations.len() >= 4);
        assert_eq!(&creations[..4], &[true; 4]);
        assert!(!game.map_loading);
        assert!(game.reset(Faction::Usa, Faction::Usa).is_err());
        assert!(!game.map_loading);
        let kind = game.catalog.len();
        game.catalog
            .push(tests::fixture_type(Faction::Usa, Kind::Infantry));
        let object = game.spawn(kind, 0, [355.0, 255.0], true);
        assert!(
            game.presentation
                .weapon_fx
                .iter()
                .any(|event| matches!(event,
            WeaponFxEvent::DrawableCreated { object: id, type_index, validate_logic: false }
                if *id == object && *type_index == kind))
        );
    }

    #[test]
    fn drawable_replacement_prepends_old_object_without_changing_object_identity() {
        let mut game = tests::game();
        let kind = game.catalog.len();
        game.catalog
            .push(tests::fixture_type(Faction::Usa, Kind::Infantry));
        let older = game.spawn(kind, 0, [355.0, 255.0], true);
        let newer = game.spawn(kind, 0, [365.0, 255.0], true);
        assert!(game.entities[older].drawable_birth() < game.entities[newer].drawable_birth());
        let count = game.entities.len();
        game.renew_drawable_birth(older);
        assert!(game.entities[older].drawable_birth() > game.entities[newer].drawable_birth());
        let latest = game.spawn(kind, 0, [375.0, 255.0], true);
        assert!(game.entities[latest].drawable_birth() > game.entities[older].drawable_birth());
        assert_eq!(latest, count);
        assert_eq!(
            game.entities[older].position.map(f32::to_bits),
            [355.0_f32, 255.0].map(f32::to_bits)
        );
    }
}
#[cfg(test)]
mod tests;

pub const DAMAGE_TYPE_COUNT: usize = 38;

pub const CELL_SIZE: f32 = 10.0;
// Core GameCommon.h: fixed simulation clock, independent of client rendering.
pub const LOGIC_FRAMES_PER_SECOND: u32 = 30;
pub const LOGIC_FRAMES_PER_SECOND_SIGNED: i32 = 30;
pub const LOGIC_FRAMES_PER_SECOND_REAL: f32 = 30.0;
const STEP_SECONDS: f32 = 1.0 / LOGIC_FRAMES_PER_SECOND_REAL;
// Core GameCommon.h: includes neutral and retained authored civilian sides.
pub const MAX_PLAYER_COUNT: usize = 16;
// Thing::isSignificantlyAboveTerrain: more than three frames of gravity to land.
const AIRBORNE_HEIGHT_GRAVITY_FACTOR: f32 = -9.0;

mod catalog;
pub use catalog::{
    AiRules, BehaviorData, BodyKind, BuildRules, Buildable, CrushRules, DamageType, DeathType,
    EconomyRules, Faction, GeometryBounds, GroupKind, Kind, MovementSurface, ProductionExit,
    QueueExit, SourceScoring, TypeLimit, UnitAi, UnitAiUpdate, UnitType,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Player {
    selected_objects: Vec<usize>,
    preordered: bool,
    units_should_hunt: bool,
    supply_centers: Vec<usize>,
    supply_warehouses: Vec<usize>,
    production_cost_changes: Vec<neutral_tech::ProductionCostChange>,
    battle_plans: battle_plan::Army,
    upgrades: Vec<String>,
    upgrades_in_progress: Vec<String>,
    pub faction: Faction,
    pub side: Option<String>,
    pub playable_side: bool,
    pub color: Option<u32>,
    pub statistics: ScoreKeeper,
    pub cash: u32,
    pub power: i32,
    pub rank: u32,
    pub skill_points: u32,
    pub science_points: u32,
    sciences: Vec<String>,
    acquired_sciences: Vec<String>,
    completed_upgrades: Vec<String>,
    cash_bounty: f32,
    power_ready_at: Vec<Option<u64>>,
    special_power_ready: std::collections::BTreeMap<String, u32>,
    academy: results::AcademyStats,
    energy: economy::Energy,
    native_money: economy::MoneyState,
    radar: radar_update::PlayerRadar,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum Order {
    Enter(usize),
    ExitContainer,
    HackInternet,
    Idle,
    Move([f32; 2]),
    Exit([f32; 3]),
    Attack(usize),
    AttackArea,
    AttackMove([f32; 2]),
    Guard([f32; 2]),
    FollowPath,
    Build(usize),
    Repair(usize),
    RepairAt(usize),
    Harvest(usize),
    ReturnSupply,
    CleanHazard(u64),
    FireAt { position: [f32; 2], weapon: usize },
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum ProductionItem {
    Unit(usize),
    Upgrade(usize),
}

pub use economy::production_instances::Rules as ProductionRules;

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Production {
    quantity: u32,
    produced: u32,
    parking_door: Option<usize>,
    pub id: i32,
    pub item: ProductionItem,
    pub remaining_seconds: f32,
    pub total_seconds: f32,
    elapsed_frames: f32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Entity {
    selectable: bool,
    behaviors: behavior_instances::State,
    mines: minefield::State,
    drawable: DrawableState,
    native_projectile: Option<u64>,
    projectile_flight: Option<projectiles::Flight>,
    native_hazard: Option<u64>,
    physics_control: force_event::PhysicsControl,
    pub ai: ai_dispatch::State,
    update_owner: usize,
    spy_vision: spy_vision::State,
    radar: radar_update::State,
    /// Retained native `DisabledTypes` bits; UNDERPOWERED is changed by Energy callbacks.
    disabled_status: u32,
    disabled_observed: u32,
    crew: crew::State,
    queue_exit: production_exit::QueueState,
    aircraft: Option<aircraft::State>,
    parking: Option<parking::State>,
    fire: Option<fire::State>,
    stealth: Option<Box<stealth::State>>,
    flammable: fire::flammable::ObjectState,
    car_bomb: Option<car_bombs::State>,
    death_lifecycle: Option<Box<death_lifecycle::State>>,
    structure_death: Option<Box<structure_death::State>>,
    spectre: Option<spectre::State>,
    nuclear_launcher: nuclear_launcher::State,
    special_power_completions: Vec<special_power_completion::State>,
    emp: emp::State,
    emp_until: u32,
    default_disabled_until: u32,
    neutron_missile: neutron_missile::State,
    radius_decal: Option<radius_decal::State>,
    deployment: Option<deployment::State>,
    physical: Option<Box<physical_ocl::State>>,
    helix: helix::State,
    parachute: Option<parachute::State>,
    poison: hazards::PoisonState,
    helpers: object_helpers::State,
    object_status: u64,
    private_status: u8,
    battle_plan: Option<Box<battle_plan::State>>,
    battle_bonuses: battle_plan::Bonuses,
    salvage: salvage::State,
    attachment: overlord::State,
    horde: horde::State,
    chinook: Option<Box<chinook::State>>,
    flight: Option<Box<flight::Motion>>,
    containment: containment::State,
    assault: Option<Box<assault_transport::State>>,
    delivery: Option<Box<deliver_payload::State>>,
    hacking: income::State,
    maintenance: maintenance::MaintenanceState,
    pub type_index: usize,
    pub owner: usize,
    pub position: [f32; 2],
    pub layer: u8,
    trigger_position: [i32; 2],
    shroud_range_override: Option<f32>,
    // Immutable map structures retain GameLogic's authored ground-relative Z.
    placed_height_offset: Option<f32>,
    pub facing: f32,
    transform: Option<physical_ocl::transform::Matrix>,
    pub health: f32,
    pub max_health: f32,
    pub experience: i32,
    experience_sink: Option<usize>,
    pub veterancy: u8,
    veterancy_upgrades: u8,
    pub build_progress: f32,
    pub cargo: u32,
    pub docking_flags: u8,
    dock: Option<economy::DockState>,
    pub queue: VecDeque<Production>,
    additional_production: Vec<economy::production_instances::State>,
    production_door_flags: u16,
    next_production_id: i32,
    pub rally_point: Option<[f32; 3]>,
    damage_state: combat::DamageState,
    body_geometry: Option<body_geometry::State>,
    firing: firing::FiringTracker,
    weapon_set: weapons::State,
    hacked_until: u64,
    production_doors: parking::doors::State,
    health_box_offset: [f32; 3],
    battle_bus: Option<battle_bus::State>,
    combat_bike: combat_bike::State,
    live_physics: Option<physical_ocl::LiveState>,
    railroad: Option<railroad::State>,
    producer: Option<usize>,
    pub construction_percent: f32,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum ConstructionPhase {
    Approach,
    Build,
}

/// Original `SupplyCenterDockUpdate` data and pristine model-space docking bones.
#[derive(serde::Serialize)]
pub struct SupplyDock {
    pub number_approaches: i32,
    pub approach_bones: usize,
    pub temporary_stealth_frames: u32,
    pub approaches: Vec<[f32; 3]>,
    pub enter: Option<[f32; 3]>,
    pub action: Option<[f32; 3]>,
    pub exit: Option<[f32; 3]>,
    pub allows_passthrough: bool,
}

/// Independent source docking model-condition bits, shared by actor and dock.
pub mod docking_flags {
    pub const DOCKING: u8 = 1;
    pub const BEGINNING: u8 = 2;
    pub const ACTIVE: u8 = 4;
    pub const ENDING: u8 = 8;
}

#[derive(serde::Serialize, serde::Deserialize)]
enum ConstructionState {
    Complete,
    Awaiting,
    Active,
    Interrupted,
}

impl Entity {
    #[must_use]
    pub const fn drawable_transform_revision(&self) -> u64 {
        self.drawable.transform_revision
    }
}

// Drawable.h TerrainDecalType values selected by the admitted logic consumers.
#[derive(serde::Serialize, serde::Deserialize)]
pub enum TerrainDecal {
    None,
    Crate,
    Horde,
    HordeNationalism,
    HordeVehicle,
    HordeFanaticism,
    ChemicalSuit,
}

// The logic-to-drawable adapter retains the last notified pose and model state.
#[derive(serde::Serialize, serde::Deserialize)]
struct DrawableState {
    birth: u64,
    present: bool,
    selected: u8,
    hidden: bool,
    hidden_by_stealth: bool,
    status: u32,
    tint_status: u32,
    decal_fade_request: Option<[f32; 2]>,
    ocl_fade: Option<object_creation::Fade>,
    terrain_decal: TerrainDecal,
    animation_completion: Option<(u64, u32, bool)>,
    animation_frame: Option<(u64, i32)>,
    transform_position: [f32; 3],
    transform_revision: u64,
    notified_transform: Option<([f32; 3], [[f32; 3]; 3])>,
    transform_angle: f32,
    instance_matrix: Option<[[f32; 4]; 3]>,
    safe_occlusion_frame: u32,
    #[serde(deserialize_with = "crate::skirmish::persistence::condition::optional")]
    slave_condition: Option<crate::skirmish::persistence::condition::Name>,
    model_conditions: ModelConditions,
    sub_objects: Vec<SubObjectOverride>,
}

impl DrawableState {
    const fn for_construction(complete: bool, environment: ModelEnvironment) -> Self {
        Self {
            birth: 0,
            present: true,
            selected: 0,
            hidden: false,
            hidden_by_stealth: false,
            tint_status: 0,
            status: 2, // DRAWABLE_STATUS_DEFAULT = DRAWABLE_STATUS_SHADOWS.
            decal_fade_request: None,
            ocl_fade: None,
            terrain_decal: TerrainDecal::None,
            animation_completion: None,
            animation_frame: None,
            transform_position: [0.0; 3],
            transform_revision: 0,
            notified_transform: None,
            transform_angle: 0.0,
            instance_matrix: None,
            safe_occlusion_frame: 0,
            slave_condition: None,
            model_conditions: {
                let mut conditions = ModelConditions::for_construction(complete);
                conditions.set_flag(
                    ModelConditions::NIGHT,
                    matches!(environment.night, Some(true)),
                );
                conditions.set_flag(
                    ModelConditions::SNOW,
                    matches!(environment.snow, Some(true)),
                );
                conditions
            },
            sub_objects: Vec::new(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ModelConditions {
    preordered: bool,
    flags: u128,
    constructing: bool,
    production: bool,
    production_pending: Option<bool>,
    construction: ConstructionState,
}

impl ModelConditions {
    // Native ModelState.h saved flag indices.
    const TOPPLED: u128 = 1;
    const NIGHT: u128 = 1 << 7;
    const SNOW: u128 = 1 << 8;
    const BURNED: u128 = 1 << 63;
    const PARACHUTING: u128 = 1 << 9;
    const EXPLODED_FLAILING: u128 = 1 << 89;
    const CAPTURED: u128 = 1 << 88;
    const SECOND_LIFE: u128 = 1 << 110;
    const EXPLODED_BOUNCING: u128 = 1 << 90;
    const POST_COLLAPSE: u128 = 1 << 48;
    const MOVING: u128 = 1 << 49;
    const OVER_WATER: u128 = 1 << 76;
    const PRONE: u128 = 1 << 54;
    const FREEFALL: u128 = 1 << 55;
    const PANICKING: u128 = 1 << 60;
    const RAPPELLING: u128 = 1 << 80;

    const fn set_flag(&mut self, flag: u128, enabled: bool) {
        if enabled {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }

    const fn has_flag(&self, flag: u128) -> bool {
        self.flags & flag != 0
    }

    const fn for_construction(complete: bool) -> Self {
        Self {
            preordered: false,
            flags: 0,
            constructing: false,
            production: false,
            production_pending: None,
            construction: if complete {
                ConstructionState::Complete
            } else {
                ConstructionState::Awaiting
            },
        }
    }
}

impl Entity {
    #[must_use]
    pub const fn layer(&self) -> u8 {
        self.layer
    }

    /// Native creator identity, retained after production exits and object death.
    #[must_use]
    pub const fn producer(&self) -> Option<usize> {
        self.producer
    }

    /// Source object of the last damaging hit, including a retained corpse.
    #[must_use]
    pub const fn last_attacker(&self) -> Option<usize> {
        self.damage_state.last_attacker
    }

    #[must_use]
    pub const fn death_type(&self) -> DeathType {
        self.damage_state.death_type
    }

    /// Ground move-state condition, including its turning frames.
    #[must_use]
    pub fn moving(&self) -> bool {
        self.alive()
            && self
                .drawable
                .model_conditions
                .has_flag(crate::skirmish::ModelConditions::MOVING)
    }

    #[must_use]
    pub fn actively_constructing(&self) -> bool {
        self.alive()
            && (self.drawable.model_conditions.constructing
                || self.drawable.model_conditions.production)
    }

    #[must_use]
    pub fn awaiting_construction(&self) -> bool {
        self.alive()
            && matches!(
                self.drawable.model_conditions.construction,
                ConstructionState::Awaiting
            )
    }

    #[must_use]
    pub fn partially_constructed(&self) -> bool {
        self.alive()
            && matches!(
                self.drawable.model_conditions.construction,
                ConstructionState::Active | ConstructionState::Interrupted
            )
    }

    #[must_use]
    pub fn actively_being_constructed(&self) -> bool {
        self.alive()
            && matches!(
                self.drawable.model_conditions.construction,
                ConstructionState::Active
            )
    }

    /// Requested Alt-waypoint goals, never the pathfinder's internal route cells.
    #[must_use]
    pub fn waypoint_path(&self) -> Option<(&[[f32; 3]], usize)> {
        matches!(self.ai.order, Order::FollowPath)
            .then_some((self.ai.waypoints.points.as_slice(), self.ai.waypoints.index))
    }

    #[must_use]
    pub fn alive(&self) -> bool {
        self.exists() && self.health > 0.0
    }

    #[must_use]
    pub fn complete(&self) -> bool {
        self.alive() && self.build_progress >= 1.0 && !self.selling()
    }
}

/// A `SupplyWarehouseDockUpdate` instance. Geometry and lifetime belong to its Object.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Supply {
    pub object: usize,
    pub boxes: u32,
}

mod map_layout;
pub use map_layout::{
    Footprint, MapFence, MapLayout, MapObstacle, MapWorldObject, MapWorldPlacement,
    ModelEnvironment, PlayerStart,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Shot {
    pub weapon_type: usize,
    pub weapon_index: usize,
    pub weapon_slot: usize,
    pub barrel: usize,
    pub source: usize,
    pub target: Option<usize>,
    pub source_position: [f32; 3],
    pub source_facing: f32,
    pub target_position: [f32; 3],
    pub veterancy: u8,
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub owner: usize,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Projectile {
    pub object: Option<usize>,
    pub weapon_type: usize,
    pub weapon_index: usize,
    pub weapon_slot: usize,
    pub id: u64,
    pub position: [f32; 2],
    pub destination: [f32; 2],
    pub owner: usize,
    target: Option<usize>,
    pub hazard_target: Option<u64>,
    pub source: usize,
    pub veterancy: u8,
    damage_bonus: f32,
    damage_state: battle_plan::Damage,
    direct: Option<projectiles::DirectHit>,
}

mod presentation_events;
pub use presentation_events::{
    PresentationEvents, ProjectileFxEvent, ProjectileFxStage, WeaponFxEvent,
};

#[derive(serde::Serialize)]
pub struct Skirmish {
    #[serde(skip)]
    mode: shell::Mode,
    pub rope_drawables: chinook::RopeDrawables,
    pub presentation: PresentationEvents,
    #[serde(skip_serializing)]
    delivery_lists: Vec<deliver_payload::Rules>,
    hulk_lifetime_override: Option<u32>,
    playable_extent: [[f32; 2]; 2],
    border_extent: [[f32; 2]; 2],
    pub spectre_selections: Vec<usize>,
    pub spawn_selection_events: Vec<Vec<usize>>,
    pub deselected_objects: Vec<usize>,
    pub slow_death_scale: f32,
    #[serde(skip)]
    shared_power_queries: special_power::queries::Queries,
    pub special_power_triggers: Vec<special_power::Trigger>,
    pub completed_special_powers: Vec<special_power::Trigger>,
    pub draw_icon_ui: bool,
    update_scheduler: module_updates::Scheduler,
    update_objects: Vec<module_updates::Object>,
    projectile_indices: std::collections::BTreeMap<u64, usize>,
    hazard_indices: std::collections::BTreeMap<u64, usize>,
    team_membership: team_membership::Membership,
    #[serde(skip_serializing)]
    command_buttons: command_button_hunt::Definitions,
    #[serde(skip_serializing)]
    command_set_products: std::collections::BTreeMap<String, Vec<String>>,
    pub gravity: f32,
    fire_history: std::collections::BTreeMap<String, fire::history::History>,
    civilian_objects: std::collections::BTreeSet<usize>,
    pub construction_clears: Vec<ConstructionClear>,
    pub hazards: Vec<hazards::Field>,
    pub projectile_streams: Vec<projectile_stream::Stream>,
    hazard_serial: u64,
    #[serde(skip_serializing)]
    disabled_sounds: [String; 4],
    pub idle_workers: Vec<(usize, usize)>,
    tunnels: Vec<tunnel::Network>,
    caves: Vec<Option<tunnel::Network>>,
    map_objects: map_scripts::ObjectNames,
    map_scripts: map_scripts::State,
    map_side_state: map_scripts::SideState,
    bridge_objects: Vec<bridges::Binding>,
    radar_terrain_refresh_frame: u32,
    auto_deposit_upgrade: AutoDepositUpgradeLookup,
    radar_event_serial: u64,
    logic_update: bool,
    map_loading: bool,
    #[serde(skip_serializing)]
    pub catalog: Vec<UnitType>,
    pub entities: Vec<Entity>,
    pub players: Vec<Player>,
    retaliation_enabled: Vec<bool>,
    pub supplies: Vec<Supply>,
    pub projectiles: Vec<Projectile>,
    projectile_terrain: Option<projectiles::Terrain>,
    projectile_serial: u64,
    next_drawable_birth: u64,
    pub tick: u64,
    pub outcome: Option<usize>,
    pub ended_at: Option<u64>,
    pub end_game_at: Option<u64>,
    pub defeated: Vec<bool>,
    pub occupied: Vec<bool>,
    pub slots: Vec<PlayerSlot>,
    original_lobby_slots: Vec<PlayerSlot>,
    faction_choices: Vec<Faction>,
    pub player_colors: Vec<Option<usize>>,
    pub start_positions: Vec<Option<usize>>,
    grid: Grid,
    navigation: Grid,
    navigation_obstacles: movement::obstacles::Obstacles,
    path_service: path_service::Service,
    group_ids: group::Ids,
    rubble_navigation: Option<Grid>,
    cliff_navigation: Option<Grid>,
    movement_terrain: crate::terrain::TerrainMap,
    occupancy: occupancy::Occupancy,
    partition: partition::Partition,
    visibility: visibility::Visibility,
    #[serde(skip_serializing)]
    rules: EconomyRules,
    superweapon_limit: u32,
    #[serde(skip_serializing)]
    ai_rules: AiRules,
    random: [u32; 6],
    #[serde(skip_serializing)]
    layout: MapLayout,
    #[serde(skip_serializing)]
    progression: Option<ProgressionRules>,
    repair_markers: Vec<progression::RepairMarker>,
    opponents: Vec<Option<opponent::Opponent>>,
    #[serde(skip_serializing)]
    opponent_rules: Option<std::sync::Arc<OpponentRules>>,
    attack_priorities: Vec<opponent::priorities::AttackPriority>,
    trigger_state: opponent::map::TriggerState,
    opponent_sequences: Vec<(usize, usize)>,
}
