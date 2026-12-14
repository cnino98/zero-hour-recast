//! Authored object and AI rules, independent of mutable match state.
use super::{
    AssistedTargeting, DAMAGE_TYPE_COUNT, FactoryBib, Footprint, Locomotor, LocomotorSets,
    MaintenanceRules, NeutralTechRules, ProductionRules, SubObjectUpgrade, UnitProgression,
    VeterancyRules, WeaponRules, WeaponSetRules, aircraft, auto_find_healing, battle_bus,
    battle_plan, bone_fx, bridge_behavior, bunker_buster, car_bombs, cash_hack, chinook, cleanup,
    combat_bike, command_button_hunt, containment, contamination, countermeasures,
    create_object_die, damage_fx, death_callbacks, death_lifecycle, death_weapons, deliver_payload,
    demo_trap, deployment, drones, dynamic_shroud, eject_pilot, emp, fire, gps_scrambler, hazards,
    height_die, hijacker, hive_body, horde, income, instant_death, laser_update, leaflet_drop,
    map_crates, minefield, model_bones, module_updates, neutron_blast, neutron_missile,
    nuclear_launcher, object_creation, overlord, parachute, parking, particle_uplink, physical_ocl,
    pilot_find_vehicle, point_defense, power_ocl, projectiles, radar_update, railroad,
    reinforcement_timer, sabotage, salvage, smart_bomb, spawn, special_ability, special_power,
    special_power_completion, spectre, spy_vision, spy_vision_power, stealth, sticky_bomb,
    structure_death, supply, supply_crippling, toppling, turret, unit_crate, veterancy_crate,
    visibility, weapon_bonus_update,
};

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Faction {
    Usa,
    China,
    Gla,
    Civilian,
    UsaAirForce,
    UsaLaser,
    UsaSuperweapon,
    ChinaTank,
    ChinaInfantry,
    ChinaNuke,
    GlaToxin,
    GlaDemolition,
    GlaStealth,
}

impl Faction {
    #[must_use]
    pub const fn player_template(self) -> &'static str {
        match self {
            Self::Usa => "FactionAmerica",
            Self::China => "FactionChina",
            Self::Gla => "FactionGLA",
            Self::Civilian => "FactionCivilian",
            Self::UsaAirForce => "FactionAmericaAirForceGeneral",
            Self::UsaLaser => "FactionAmericaLaserGeneral",
            Self::UsaSuperweapon => "FactionAmericaSuperWeaponGeneral",
            Self::ChinaTank => "FactionChinaTankGeneral",
            Self::ChinaInfantry => "FactionChinaInfantryGeneral",
            Self::ChinaNuke => "FactionChinaNukeGeneral",
            Self::GlaToxin => "FactionGLAToxinGeneral",
            Self::GlaDemolition => "FactionGLADemolitionGeneral",
            Self::GlaStealth => "FactionGLAStealthGeneral",
        }
    }

    #[must_use]
    pub const fn base(self) -> Self {
        match self {
            Self::Usa | Self::UsaAirForce | Self::UsaLaser | Self::UsaSuperweapon => Self::Usa,
            Self::China | Self::ChinaTank | Self::ChinaInfantry | Self::ChinaNuke => Self::China,
            Self::Gla | Self::GlaToxin | Self::GlaDemolition | Self::GlaStealth => Self::Gla,
            Self::Civilian => Self::Civilian,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Kind {
    Crate,
    CommandCenter,
    Builder,
    SupplyCenter,
    Barracks,
    Factory,
    PowerPlant,
    TechBuilding,
    Defense,
    Infantry,
    Tank,
    Vehicle,
    Harvester,
    Effect,
}

impl Kind {
    #[must_use]
    pub const fn is_building(self) -> bool {
        matches!(
            self,
            Self::CommandCenter
                | Self::SupplyCenter
                | Self::Barracks
                | Self::Factory
                | Self::PowerPlant
                | Self::TechBuilding
                | Self::Defense
        )
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum DamageType {
    ArmorPiercing,
    SmallArms,
    InfantryMissile,
    ComancheVulcan,
    Gattling,
    Surrender,
    Explosion,
    Laser,
    Status,
    Crush,
    Poison,
    HazardCleanup,
    Sniper,
    Flame,
    JetMissiles,
    Radiation,
    Microwave,
    KillPilot,
    Disarm,
    AuroraBomb,
    ParticleBeam,
    Melee,
    StealthjetMissiles,
    MolotovCocktail,
    Unresistable,
    Falling,
    SubdualBuilding,
    SubdualUnresistable,
    KillGarrisoned,
    SubdualVehicle,
    SubdualMissile,
    Water,
    Healing,
    Penalty,
    Hack,
    Deploy,
    Toppling,
    LandMine,
}

/// Source lethal damage reason, separate from the unported corpse lifecycle.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum DeathType {
    Normal = 0,
    None = 1,
    Crushed = 2,
    Burned = 3,
    Exploded = 4,
    Poisoned = 5,
    Toppled = 6,
    Flooded = 7,
    Suicided = 8,
    Lasered = 9,
    Detonated = 10,
    Splatted = 11,
    PoisonedBeta = 12,
    Extra2 = 13,
    Extra3 = 14,
    Extra4 = 15,
    Extra5 = 16,
    Extra6 = 17,
    Extra7 = 18,
    Extra8 = 19,
    PoisonedGamma = 20,
}

#[derive(serde::Serialize)]
pub enum MovementSurface {
    Ground,
    Air,
}

/// Source `KindOf` categories used by the two native group-column branches.
#[derive(serde::Serialize)]
pub enum GroupKind {
    Infantry,
    Vehicle,
    Aircraft,
    Helicopter,
    Other,
}

/// Original `MaxSimultaneousOfType` accepts a ushort or the match restriction token.
#[derive(serde::Serialize)]
pub enum TypeLimit {
    Count(u16),
    Superweapon,
}

#[derive(serde::Serialize)]
pub enum Buildable {
    Yes,
    No,
    IgnorePrerequisites,
    OnlyByAi,
}

#[derive(serde::Serialize)]
pub struct BuildRules {
    pub status: Buildable,
    pub objects: Vec<Vec<String>>,
    pub sciences: Vec<String>,
    pub limit: TypeLimit,
    pub linked_limit: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct GeometryBounds {
    pub center_height: f32,
    pub sphere_radius: f32,
    pub max_height: f32,
}

/// Concrete Body factory inheritance, including objects without a Body module.
#[derive(serde::Serialize)]
pub enum BodyKind {
    Absent,
    Active,
    Highlander,
    Inactive,
}

impl BodyKind {
    pub(super) const fn is_active(&self) -> bool {
        matches!(self, Self::Active | Self::Highlander)
    }
}

/// Typed authored `Behavior` module data; order remains in `behavior_modules`.
#[derive(serde::Serialize)]
pub struct BehaviorData {
    pub float_updates: Vec<bool>,
    pub particle_uplinks: Vec<particle_uplink::Rules>,
    pub ocl_powers: Vec<power_ocl::Rules>,
    pub power_weapons: Vec<WeaponRules>,
    pub cash_hack_powers: Vec<cash_hack::Rules>,
    pub spy_vision_powers: Vec<spy_vision_power::Rules>,
    pub nuclear_launcher: Option<nuclear_launcher::Rules>,
    pub special_power_completions: Vec<special_power_completion::Rules>,
    pub weapon_bonuses: Vec<weapon_bonus_update::Rules>,
    pub leaflet_drops: Vec<leaflet_drop::Rules>,
    pub smart_bombs: Vec<smart_bomb::Rules>,
    pub emp: Option<emp::Rules>,
    pub neutron_missile: Option<neutron_missile::Rules>,
    pub gps_scramblers: Vec<gps_scrambler::Rules>,
    pub dynamic_shroud: Vec<dynamic_shroud::Rules>,
    pub create_object_die: Vec<create_object_die::Rules>,
    pub eject_pilots: Vec<eject_pilot::Rules>,
    pub bridges: Vec<bridge_behavior::Rules>,
    pub neutron_blast: Vec<neutron_blast::Rules>,
    pub bone_fx: Vec<bone_fx::Rules>,
    pub damage_transitions: Vec<structure_death::TransitionRules>,
    pub command_button_hunts: Vec<command_button_hunt::Rules>,
    pub collision_weapons: Vec<fire::collide::Rules>,
    pub toppling: Vec<toppling::Rules>,
    pub mine_generators: Vec<minefield::GeneratorRules>,
    pub minefields: Vec<minefield::MineRules>,
    pub hijackers: Vec<hijacker::UpdateRules>,
    pub sticky_bombs: Vec<sticky_bomb::Rules>,
    pub special_abilities: Vec<special_ability::Rules>,
    pub assisted_targeting: Vec<AssistedTargeting>,
    pub mobs: Vec<spawn::MobRules>,
    pub spawns: Vec<spawn::Rules>,
    pub spawn_exits: Vec<Vec<spawn::Point>>,
    pub slaves: Vec<drones::Rules>,
    pub prone: Vec<f32>,
    pub supply_crippling: Vec<supply_crippling::Rules>,
    pub granted_sciences: Vec<Option<String>>,
    pub lock_weapons: Vec<usize>,
    pub object_creation: Vec<Option<object_creation::List>>,
    pub auto_find_healing: Vec<auto_find_healing::Rules>,
    pub lifetimes: Vec<[u32; 2]>,
    pub deletions: Vec<[u32; 2]>,
    pub height_die: Vec<height_die::Rules>,
    pub ocl_update: Option<reinforcement_timer::Rules>,
    pub spy_vision: Vec<spy_vision::Rules>,
    pub radar_updates: Vec<radar_update::Rules>,
    pub radar_upgrades: Vec<radar_update::Upgrade>,
    pub radar_grants: Vec<radar_update::Grant>,
    pub money_crate: Option<map_crates::Rules>,
    pub veterancy_crates: Vec<veterancy_crate::Rules>,
    pub unit_crates: Vec<unit_crate::Rules>,
    pub pilot_find_vehicle: Vec<pilot_find_vehicle::Rules>,
    pub stealth: Option<stealth::Rules>,
    pub detectors: Vec<stealth::Detector>,
    pub flammable: Vec<fire::flammable::Rules>,
    pub fire_spread: Vec<fire::flammable::SpreadRules>,
    pub car_bomb_converter: Option<car_bombs::Rules>,
    pub sabotage: Vec<sabotage::Rules>,
    pub death_weapons: Vec<death_weapons::Rules>,
    pub instant_death: Vec<instant_death::Rules>,
    pub death_fx: Vec<death_callbacks::FxRules>,
    pub crush_die: Vec<death_callbacks::CrushRules>,
    pub upgrade_die: Vec<death_callbacks::UpgradeRules>,
    pub destroy_die: Vec<death_callbacks::Conditions>,
    pub drone_upgrades: Vec<drones::Upgrade>,
    pub point_defense: Vec<point_defense::Rules>,
    pub countermeasures: Vec<countermeasures::Rules>,
    pub bunker_busters: Vec<bunker_buster::Rules>,
    pub cleanup: Vec<cleanup::Rules>,
    pub cleanup_area: Vec<cleanup::AreaRules>,
    pub fire_weapons: Vec<fire::weapon_update::Rules>,
    pub damage_weapons: Vec<fire::when_damaged::Rules>,
    pub firestorms: Vec<fire::firestorm::Rules>,
    pub contamination: Vec<contamination::Rules>,
    pub poisoned: Vec<hazards::PoisonRules>,
    pub attachments: Vec<overlord::Upgrade>,
    pub replacement_names: Vec<String>,
    pub sub_object_upgrades: Vec<SubObjectUpgrade>,
    pub propaganda: Option<overlord::Propaganda>,
    pub horde: Option<horde::Rules>,
    pub hacking: Option<income::HackerRules>,
    pub production_exit: Option<ProductionExit>,
}

#[derive(serde::Serialize)]
pub struct UnitType {
    pub command_set: String,
    pub sway_updates: usize,
    pub pristine_draws: Vec<model_bones::Draw>,
    pub combat_drop_kill_fx: Option<String>,
    pub laser_update: Option<laser_update::Rules>,
    pub behavior: BehaviorData,
    pub projectile_rules: Vec<projectiles::FlightRules>,
    pub body_damage_thresholds: [f32; 2],
    pub deliver_payload: Option<deliver_payload::TransportRules>,
    pub update_modules: Vec<module_updates::ModuleRegistration>,
    pub behavior_modules: Vec<module_updates::BehaviorRegistration>,
    pub body_kind: BodyKind,
    pub build_rules: BuildRules,
    pub neutral_tech: NeutralTechRules,
    pub minimum_health: f32,
    pub battle_bus: Option<battle_bus::Rules>,
    pub combat_bike: Option<combat_bike::Rules>,
    pub live_physics: Option<physical_ocl::LiveRules>,
    pub railroad: Option<std::sync::Arc<railroad::Rules>>,
    pub aircraft: Option<aircraft::Rules>,
    pub hijacker: Option<hijacker::Rules>,
    pub parachute: Option<parachute::Rules>,
    pub parking: Option<parking::Rules>,
    pub fire: Option<fire::Rules>,

    pub hive_body: Option<hive_body::Rules>,

    pub death_lifecycle: Option<death_lifecycle::Rules>,
    pub structure_death: Option<structure_death::Rules>,
    pub demo_trap: Vec<demo_trap::Rules>,
    pub spectre: Option<spectre::Rules>,
    pub spectre_deployments: Vec<spectre::DeploymentRules>,
    pub special_powers: Vec<special_power::Rules>,
    pub unpause_special_powers: Vec<Option<String>>,
    pub deployment: Option<deployment::Rules>,
    pub physical: Option<physical_ocl::Rules>,

    pub battle_plan: Option<battle_plan::Rules>,
    pub variations: Vec<String>,
    pub reskin: Option<String>,
    pub salvage: salvage::Rules,
    pub attachment_bone: Option<String>,
    pub attachment_point: [f32; 3],
    pub attachment_thresholds: [f32; 2],
    pub contain: Option<containment::Rules>,
    pub transport_slots: u32,
    pub kind_of: Vec<String>,
    pub turret: Option<turret::Rules>,
    pub secondary_turret: Option<turret::Rules>,
    pub turrets_linked: bool,
    pub enter_guard: bool,
    pub sight: visibility::Sight,
    pub maintenance: MaintenanceRules,
    pub veterancy: VeterancyRules,
    pub name: String,
    pub faction: Faction,
    pub kind: Kind,
    pub selectable: bool,
    pub scoring: SourceScoring,
    pub ai: UnitAi,
    pub progression: UnitProgression,
    pub cost: u32,
    pub build_seconds: f32,
    pub max_health: f32,
    pub initial_health: f32,
    pub speed: f32,
    pub locomotor: Locomotor,
    pub locomotor_sets: LocomotorSets,
    pub weapon: WeaponRules,
    pub secondary_weapon: Option<WeaponRules>,
    pub tertiary_weapon: Option<WeaponRules>,
    pub location_weapons: u8,
    pub weapon_set_rules: WeaponSetRules,
    pub weapon_upgrade_triggers: Vec<String>,
    #[serde(with = "crate::skirmish::persistence::array")]
    pub armor: [f32; DAMAGE_TYPE_COUNT],
    pub damage_fx: Vec<damage_fx::ArmorSet>,
    pub damaged_sound: String,
    pub really_damaged_sound: String,
    pub fear_sound: String,
    pub supply: supply::CollectorRules,
    pub geometry: crate::collision_geometry::Geometry,
    pub geometry_bounds: GeometryBounds,

    pub occlusion_delay: u32,
    pub fence_width: f32,

    pub placement_angle: f32,
    pub preferred_height: f32,
    pub chinook: Option<chinook::Rules>,
    pub movement_surface: MovementSurface,
    pub group_kind: GroupKind,
    pub crush: CrushRules,
    pub production: Option<Vec<(String, u32)>>,
    pub additional_production: Vec<ProductionRules>,
    pub production_queue_limit: i32,
    pub production_disabled_types: u32,
    pub production_doors: parking::DoorRules,
    pub buildable_objects: Vec<String>,
    pub factory_bib: FactoryBib,
    pub energy: i32,
}

impl UnitType {
    #[must_use]
    pub fn equivalent_to(&self, other: &Self) -> bool {
        self.name == other.name
            || self.reskin.as_ref().is_some_and(|name| name == &other.name)
            || other.reskin.as_ref().is_some_and(|name| name == &self.name)
            || (self.reskin.is_some() && self.reskin == other.reskin)
            || self
                .variations
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&other.name))
            || other
                .variations
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&self.name))
    }

    #[must_use]
    pub fn no_collide(&self) -> bool {
        self.kind_of.iter().any(|kind| kind == "NO_COLLIDE")
    }

    pub(super) fn avoid_supply(&self) -> bool {
        self.kind_of
            .iter()
            .any(|kind| kind == "CANNOT_BUILD_NEAR_SUPPLIES")
    }
}

/// Source crusher/crushable levels and the `SquishCollide` module predicate.
#[derive(serde::Serialize)]
pub struct CrushRules {
    pub crusher_level: u8,
    pub crushable_level: u8,
    pub squish_module: Option<usize>,
    pub physics_module: Option<usize>,
    pub hijacker: bool,
}

#[derive(serde::Serialize)]
pub struct SourceScoring {
    pub create: bool,
    pub destroy: bool,
    pub victory: bool,
}

/// `AIUpdateModuleData` fields used by the ground-unit order states.
#[derive(serde::Serialize)]
pub struct UnitAi {
    pub update: UnitAiUpdate,
    pub vision_range: f32,
    pub acquisition: u8,
    pub mood_check_frames: u32,
}

#[derive(serde::Serialize)]
pub enum UnitAiUpdate {
    Absent,
    Ordinary,
    Dozer,
    Worker,
    SupplyTruck,
    Wander,
}

impl UnitAi {
    pub const IDLE: u8 = 0x01;
    pub const STEALTHED: u8 = 0x02;
    pub const NO: u8 = 0x04;
    pub const NOT_WHILE_ATTACKING: u8 = 0x08;
    pub const BUILDINGS: u8 = 0x10;

    #[must_use]
    pub const fn auto_acquire(&self) -> bool {
        self.acquisition & Self::IDLE != 0
    }
    #[must_use]
    pub const fn acquire_stealthed(&self) -> bool {
        self.acquisition & Self::STEALTHED != 0
    }
    #[must_use]
    pub const fn auto_acquire_buildings(&self) -> bool {
        self.acquisition & Self::BUILDINGS != 0
    }
    #[must_use]
    pub const fn not_while_attacking(&self) -> bool {
        self.acquisition & Self::NOT_WHILE_ATTACKING != 0
    }
}

impl Default for UnitAi {
    fn default() -> Self {
        Self {
            update: UnitAiUpdate::Ordinary,
            vision_range: 0.0,
            acquisition: 0,
            mood_check_frames: 60,
        }
    }
}

/// Source `TAiData` constructor defaults, overridden by installed `AIData`.
#[derive(serde::Serialize)]
pub struct AiRules {
    pub unit_damaged_threshold: f32,
    pub attack_uses_line_of_sight: bool,
    pub crushes_infantry: bool,
    pub repulsors_enabled: bool,
    pub repulsed_distance: f32,
    pub wall_height: f32,
    pub force_idle_frames: u32,
    pub guard_inner_human: f32,
    pub guard_outer_human: f32,
    pub guard_inner_ai: f32,
    pub guard_outer_ai: f32,
    pub guard_chase_frames: u32,
    pub guard_scan_frames: u32,
    pub guard_return_scan_frames: u32,
    pub max_retaliation_distance: f32,
    pub retaliation_friends_radius: f32,
    pub min_infantry_for_group: u32,
    pub min_vehicles_for_group: u32,
    pub min_distance_for_group: f32,
    pub distance_requires_group: f32,
    pub group_move_gather_factor: f32,
    pub dozer_bored_radius_modifier: f32,
}

impl Default for AiRules {
    fn default() -> Self {
        Self {
            unit_damaged_threshold: 0.0,
            attack_uses_line_of_sight: true,
            crushes_infantry: true,
            repulsors_enabled: false,
            repulsed_distance: 0.0,
            wall_height: 0.0,
            force_idle_frames: 1,
            guard_inner_human: 0.0,
            guard_outer_human: 0.0,
            guard_inner_ai: 0.0,
            guard_outer_ai: 0.0,
            guard_chase_frames: 0,
            guard_scan_frames: 15,
            guard_return_scan_frames: 30,
            max_retaliation_distance: 210.0,
            retaliation_friends_radius: 120.0,
            min_infantry_for_group: 3,
            min_vehicles_for_group: 4,
            min_distance_for_group: 100.0,
            distance_requires_group: 0.0,
            group_move_gather_factor: 1.0,
            dozer_bored_radius_modifier: 2.0,
        }
    }
}

#[derive(serde::Serialize)]
pub struct ProductionExit {
    pub temporary_stealth_frames: u32,
    pub use_spawn_rally_point: bool,
    pub create: [f32; 3],
    pub rally: [f32; 3],
    pub snap_rally: bool,
    pub extend_rally: bool,
    pub queue: Option<QueueExit>,
}

#[derive(serde::Serialize)]
pub struct QueueExit {
    pub allow_airborne_creation: bool,
    pub delay_frames: u32,
    pub initial_burst: u32,
}

impl UnitType {
    pub(super) const fn footprint(&self, position: [f32; 2], angle: f32) -> Footprint {
        Footprint {
            position,
            angle,
            major: self.geometry.major,
            minor: self.geometry.minor,
            shape: self.geometry.shape,
        }
    }
}

#[derive(serde::Serialize)]
pub struct EconomyRules {
    pub allowed_build_height_variation: f32,
    pub min_build_edge_distance: f32,
    pub starting_cash: u32,
    pub supply_value: u32,
    pub supply_build_border: f32,
    pub low_energy_penalty_modifier: f32,
    pub min_low_energy_production_speed: f32,
    pub max_low_energy_production_speed: f32,
}
