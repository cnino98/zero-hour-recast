//! Ordered simulation presentation callbacks and their payload records.
use super::{
    CaptureEvent, DepositEvent, DozerFeedback, MoneyDepositEvent, OverchargeEvent, PromotionEvent,
    ResearchEvent, Shot, advisor, battle_plan, body_particles, bone_fx, car_bombs, cash_bounty,
    chinook, combat_bike, containment, crew, defenses, drones, emp, fake_buildings, fire,
    hacker_disable, helicopter_death, hijacker, income, laser_update, map_crates, neutron_missile,
    object_fx, object_sounds, overlord, particle_uplink, point_defense, radar_update, sabotage,
    salvage, sound_callbacks, special_ability, special_power, spectre, stealth, structure_death,
    terrain_movement, visibility,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub enum ProjectileFxStage {
    Created,
    Ignition { projectile_type: usize },
    Detonation,
    GarrisonKill,
    Lasered,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ProjectileFxEvent {
    pub weapon_type: usize,
    pub weapon_index: usize,
    pub object: Option<usize>,
    /// Native doFXObj retains its target geometry at the callback.
    pub object_geometry_radius: Option<f32>,
    pub weapon_slot: usize,
    pub projectile: u64,
    pub source: usize,
    pub position: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub veterancy: u8,
    pub stage: ProjectileFxStage,
}

/// Native weapon and projectile callbacks in their logic-phase invocation order.
#[derive(serde::Serialize, serde::Deserialize)]
pub enum WeaponFxEvent {
    BoneFx(usize),
    BodyParticles(usize),
    BodyParticlesClear(usize),
    TerrainMovement(usize),
    Chinook(chinook::VisualEvent),
    LaserInit(usize),
    DrawableCreated {
        object: usize,
        type_index: usize,
        validate_logic: bool,
    },
    DrawableDestroyed(usize),
    AbilityFeedback(usize),
    ObjectFx(usize),
    SpectreStrafe(usize),
    Firestorm(usize),
    ParticleUplinkScorch(usize),
    EmpSparks(usize),
    SuperweaponEva(usize),
    NeutronScorch(usize),
    SlaveWeld(usize),
    DestroyAttachedParticles(usize),
    Structure(usize),
    ObjectSound(usize),
    SoundCallback(usize),
    AttachedParticle(usize),
    Pilot(usize),
    Shot(usize),
    FiringSound {
        object: usize,
        weapon: usize,
        position: [f32; 3],
        clear_cells: u16,
    },
    StopFiringSound(usize),
    RapidFire {
        object: usize,
        position: [f32; 3],
    },
    Laser(usize),
    Projectile(ProjectileFxEvent),
}

/// Ordered presentation callbacks and the payload arrays referenced by their indices.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct PresentationEvents {
    pub sound_callbacks: Vec<sound_callbacks::Event>,
    pub advisor_events: Vec<advisor::Event>,
    pub bone_fx: Vec<bone_fx::Event>,
    pub body_particles: Vec<body_particles::Event>,
    pub car_bomb_events: Vec<car_bombs::Event>,
    pub sabotage_events: Vec<sabotage::Event>,
    pub hijacker_events: Vec<hijacker::Event>,
    pub terrain_movement_events: Vec<terrain_movement::Event>,
    pub burning_sound_events: Vec<fire::flammable::SoundEvent>,
    pub battle_plan_events: Vec<battle_plan::Event>,
    pub research_events: Vec<ResearchEvent>,
    pub replacement_events: Vec<fake_buildings::ReplacementEvent>,
    pub bike_selection_events: Vec<combat_bike::Selection>,
    pub promotion_events: Vec<PromotionEvent>,
    pub salvage_events: Vec<salvage::Event>,
    pub money_crate_events: Vec<map_crates::Event>,
    pub container_sounds: Vec<containment::Sound>,
    pub dozer_feedback: Vec<DozerFeedback>,
    pub hacking_events: Vec<income::Event>,
    pub deposit_events: Vec<DepositEvent>,
    pub overcharge_events: Vec<OverchargeEvent>,
    pub money_deposit_events: Vec<MoneyDepositEvent>,
    pub capture_events: Vec<CaptureEvent>,
    pub radar_events: Vec<radar_update::Event>,
    pub radar_attack_events: Vec<visibility::AttackWarning>,
    pub disable_events: Vec<hacker_disable::Event>,
    pub propaganda_events: Vec<overlord::Pulse>,
    pub assistance_events: Vec<defenses::Assistance>,
    pub stealth_events: Vec<stealth::Event>,
    pub laser_initializations: Vec<laser_update::Event>,
    pub ability_feedback: Vec<special_ability::FeedbackEvent>,
    pub attached_particles: Vec<helicopter_death::ParticleAttachment>,
    pub spectre_strafes: Vec<spectre::Strafe>,
    pub particle_uplink_scorches: Vec<particle_uplink::Scorch>,
    pub emp_sparks: Vec<emp::Sparks>,
    pub neutron_scorches: Vec<neutron_missile::Scorch>,
    pub cash_bounties: Vec<cash_bounty::Event>,
    pub superweapon_eva: Vec<special_power::EvaEvent>,
    pub pilot_events: Vec<crew::PilotEvent>,
    pub object_fx_events: Vec<object_fx::Event>,
    pub structure_events: Vec<structure_death::Event>,
    pub object_sounds: Vec<object_sounds::Event>,
    pub firestorm_events: Vec<fire::firestorm::Event>,
    pub slave_welds: Vec<drones::WeldEvent>,
    pub shots: Vec<Shot>,
    pub laser_shots: Vec<point_defense::Shot>,
    pub weapon_fx: Vec<WeaponFxEvent>,
}

impl PresentationEvents {
    pub(super) const fn new() -> Self {
        Self {
            advisor_events: Vec::new(),
            sound_callbacks: Vec::new(),
            bone_fx: Vec::new(),
            body_particles: Vec::new(),
            car_bomb_events: Vec::new(),
            sabotage_events: Vec::new(),
            hijacker_events: Vec::new(),
            terrain_movement_events: Vec::new(),
            burning_sound_events: Vec::new(),
            battle_plan_events: Vec::new(),
            research_events: Vec::new(),
            replacement_events: Vec::new(),
            bike_selection_events: Vec::new(),
            promotion_events: Vec::new(),
            salvage_events: Vec::new(),
            money_crate_events: Vec::new(),
            container_sounds: Vec::new(),
            dozer_feedback: Vec::new(),
            hacking_events: Vec::new(),
            deposit_events: Vec::new(),
            overcharge_events: Vec::new(),
            money_deposit_events: Vec::new(),
            capture_events: Vec::new(),
            radar_events: Vec::new(),
            radar_attack_events: Vec::new(),
            disable_events: Vec::new(),
            propaganda_events: Vec::new(),
            assistance_events: Vec::new(),
            stealth_events: Vec::new(),
            laser_initializations: Vec::new(),
            ability_feedback: Vec::new(),
            attached_particles: Vec::new(),
            spectre_strafes: Vec::new(),
            particle_uplink_scorches: Vec::new(),
            emp_sparks: Vec::new(),
            neutron_scorches: Vec::new(),
            cash_bounties: Vec::new(),
            superweapon_eva: Vec::new(),
            pilot_events: Vec::new(),
            object_fx_events: Vec::new(),
            structure_events: Vec::new(),
            object_sounds: Vec::new(),
            firestorm_events: Vec::new(),
            slave_welds: Vec::new(),
            shots: Vec::new(),
            laser_shots: Vec::new(),
            weapon_fx: Vec::new(),
        }
    }

    pub(super) fn begin_frame(&mut self, tick: u64) {
        self.terrain_movement_events.clear();
        self.money_crate_events.clear();
        self.pilot_events.clear();
        self.stealth_events.clear();
        self.bone_fx.clear();
        self.body_particles.clear();
        self.object_fx_events.clear();
        self.structure_events.clear();
        self.object_sounds.clear();
        self.car_bomb_events.retain(|event| event.frame + 1 >= tick);
        self.hijacker_events.retain(|event| event.frame + 1 >= tick);
        self.sabotage_events.retain(|event| event.frame + 1 >= tick);
        self.laser_shots.retain(|event| event.frame + 1 >= tick);
        self.shots.clear();
        self.battle_plan_events
            .retain(|event| event.frame + 1 >= tick);
        self.research_events.retain(|event| event.frame + 1 >= tick);
        self.advisor_events.retain(|event| event.frame + 1 >= tick);
        self.replacement_events
            .retain(|event| event.frame + 1 >= tick);
        self.promotion_events
            .retain(|event| event.frame + 1 >= tick);
        self.salvage_events.retain(|event| event.frame + 1 >= tick);
        self.container_sounds
            .retain(|event| event.frame + 1 >= tick);
        self.propaganda_events.clear();
        self.assistance_events.clear();
        self.weapon_fx.clear();
        self.sound_callbacks.clear();
        self.slave_welds
            .retain(|event| event.weld.frame + 1 >= tick);
        self.spectre_strafes.clear();
        self.particle_uplink_scorches.clear();
        self.emp_sparks.clear();
        self.neutron_scorches.clear();
        self.cash_bounties.clear();
        self.superweapon_eva.clear();
        self.attached_particles.clear();
        self.laser_initializations.clear();
        self.ability_feedback.clear();
    }

    pub(super) fn advance_radar(&mut self, tick: u64) {
        self.radar_events.retain(|event| event.frame + 1 >= tick);
        self.radar_attack_events
            .retain(|event| event.frame + 1 >= tick);
    }

    pub(super) fn advance_feedback(&mut self, tick: u64) {
        self.hacking_events.retain(|event| event.frame + 1 >= tick);
        self.capture_events.retain(|event| event.frame + 1 >= tick);
        self.disable_events.retain(|event| event.frame + 1 >= tick);
    }
}
