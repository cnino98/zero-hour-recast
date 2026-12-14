//! Native `AIUpdate` interface state, state-machine continuations and locomotion.
use crate::grid::Cell;
use crate::skirmish::{
    AiRules, ConstructionPhase, Entity, Order, Skirmish, UnitType, ai, ai_goals, blocking,
    builder_disarm, economy, locomotor, path_following, path_service, turret,
};

/// State for the actual AI module. A native object has one AI interface.
/// Registration index is its authored UPDATE identity, never its Entity index.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct State {
    pub(in crate::skirmish) registration: Option<usize>,
    pub(in crate::skirmish) completed_waypoint: Option<i32>,
    pub(in crate::skirmish) follow_waypoint: Option<super::follow_waypoint::State>,
    pub(in crate::skirmish) current_victim: Option<usize>,
    ai_dead: bool,
    pub(in crate::skirmish) in_update: bool,
    pub(in crate::skirmish) primary: super::primary::State,
    pub(in crate::skirmish) recruitable: bool,
    pub(in crate::skirmish) idle: Idle,
    pub(in crate::skirmish) hunt: Option<super::hunt::State>,
    pub(in crate::skirmish) tunnel_guard: Option<super::tunnel_guard::State>,
    pub(in crate::skirmish) rappel: Option<super::rappel::State>,
    pub(in crate::skirmish) dozer: Option<super::dozer::State>,
    command_revision: u64,
    pub(in crate::skirmish) command: ai_goals::Command,
    pub(in crate::skirmish) motion: locomotor::GroundMotion,
    pub(in crate::skirmish) surface_locomotor: usize,
    pub(in crate::skirmish) locomotor_set: u8,
    pub(in crate::skirmish) surface_motion: Vec<locomotor::SavedGroundState>,
    pub(in crate::skirmish) blocking: blocking::Blocking,
    pub(in crate::skirmish) path_request: path_service::State,
    pub order: Order,
    pub(in crate::skirmish) waypoints: ai::Waypoints,
    pub(in crate::skirmish) ai_target: Option<usize>,
    pub(in crate::skirmish) attack_context: builder_disarm::Attack,
    pub(in crate::skirmish) mood: ai::Mood,
    pub(in crate::skirmish) guard: ai::GuardState,
    pub(in crate::skirmish) attack_priority: Option<usize>,
    pub(in crate::skirmish) path: crate::grid::Route,
    pub(in crate::skirmish) path_goal: Option<Cell>,
    pub(in crate::skirmish) path_endpoint: Option<[f32; 2]>,
    pub(in crate::skirmish) ground_path: Option<path_following::Path>,
    pub(in crate::skirmish) construction_dock: Option<[f32; 2]>,
    pub(in crate::skirmish) construction_phase: ConstructionPhase,
    pub(in crate::skirmish) action_frames: f32,
    pub(in crate::skirmish) docking: Option<economy::Docking>,
    pub(in crate::skirmish) supply: economy::SupplyAi,
    pub turret: turret::State,
    pub secondary_turret: Option<turret::State>,
    pub(in crate::skirmish) attack: Option<crate::skirmish::combat::attack::State>,
    pub(in crate::skirmish) attack_move: super::attack_move::State,
    pub(in crate::skirmish) ignored_producer: Option<usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Idle {
    pub(in crate::skirmish) needs_init: bool,
    pub(in crate::skirmish) sleep_offset: u32,
}

impl State {
    pub(in crate::skirmish) fn new(
        unit: &UnitType,
        tick: u64,
        position: [f32; 2],
        rules: &AiRules,
    ) -> Self {
        Self {
            registration: None,
            completed_waypoint: None,
            follow_waypoint: None,
            current_victim: None,
            ai_dead: false,
            in_update: false,
            primary: super::primary::State {
                initialized: false,
                sleep_until: 0,
            },
            recruitable: true,
            idle: Idle {
                needs_init: false,
                sleep_offset: 0,
            },
            hunt: None,
            tunnel_guard: None,
            rappel: None,
            dozer: None,
            command_revision: 0,
            command: ai_goals::Command::new(),
            motion: locomotor::GroundMotion::new(tick),
            surface_locomotor: 0,
            locomotor_set: locomotor::set::NORMAL,
            surface_motion: Vec::new(),
            blocking: blocking::Blocking::new(),
            path_request: path_service::State::new(),
            order: Order::Idle,
            waypoints: ai::Waypoints::new(),
            ai_target: None,
            attack_context: builder_disarm::Attack::new(),
            mood: ai::Mood::new(tick + u64::from(rules.force_idle_frames)),
            guard: ai::GuardState::new(position),
            attack_priority: None,
            path: crate::grid::Route::new(),
            path_goal: None,
            path_endpoint: None,
            ground_path: None,
            construction_dock: None,
            construction_phase: ConstructionPhase::Approach,
            action_frames: 0.0,
            docking: None,
            supply: economy::SupplyAi::new(),
            turret: turret::State::new(unit.turret.as_ref()),
            secondary_turret: unit
                .secondary_turret
                .as_ref()
                .map(|rules| turret::State::new(Some(rules))),
            attack: None,
            attack_move: super::attack_move::State::new(),
            ignored_producer: None,
        }
    }
}

impl State {
    /// Callbacks can replace the active command before the caller resumes.
    pub(in crate::skirmish) const fn command_revision(&self) -> u64 {
        self.command_revision
    }

    pub(in crate::skirmish) const fn advance_command_revision(&mut self) {
        self.command_revision = self
            .command_revision
            .checked_add(1)
            .expect("AI command revision overflow");
    }

    /// Reset nested continuations after the owning world has dispatched state exits.
    pub(in crate::skirmish) fn reset_for_order(&mut self, order: Order, ground_move: bool) {
        if !ground_move {
            self.ignored_producer = None;
        }
        if self.motion.is_moving() {
            self.motion.end_move();
        }
        self.motion.movement_active = false;
        if !ground_move {
            self.motion.clear_goal();
        }
        self.blocking.retry_at = None;
        self.order = order;
        self.command.main_state = ai_goals::MainState::Active;
        self.guard.area = None;
        self.guard.object = None;
        self.guard.flying_only = false;
        if !ground_move {
            self.path.clear();
            self.path_goal = None;
            self.path_endpoint = None;
            self.ground_path = None;
        }
        self.command.move_to.waiting = self.path_request.pending.is_some();
        self.command.path_extra_distance = 0.0;
        self.construction_dock = None;
        self.construction_phase = ConstructionPhase::Approach;
        self.action_frames = 0.0;
        self.docking = None;
        self.ai_target = None;
        let forced = self.attack_context.forced;
        self.attack_context = builder_disarm::Attack::new();
        self.attack_context.source = match self.command.last_command_source {
            0 => builder_disarm::Source::Player,
            1 => builder_disarm::Source::Script,
            2 => builder_disarm::Source::Ai,
            3 => builder_disarm::Source::Dozer,
            _ => unreachable!("native CommandSourceType"),
        };
        self.attack_context.forced = forced;
        self.waypoints.points.clear();
        self.waypoints.index = 0;
        self.waypoints.exit_quick_pending = false;
    }

    /// `DozerActionDoActionState` retains its task when nested movement becomes idle.
    pub(in crate::skirmish) const fn arrive_construction_dock(
        &mut self,
        building: usize,
        goal: [f32; 2],
    ) {
        self.order = Order::Build(building);
        self.construction_dock = Some(goal);
        self.construction_phase = ConstructionPhase::Build;
    }
}

// SH AIUpdate.h 405 and AIUpdate.cpp 1193 distinguish this flag from the current AI_DEAD state.
impl Entity {
    pub(in crate::skirmish) const fn is_ai_dead(&self) -> bool {
        self.ai.ai_dead
    }
}

impl Skirmish {
    pub(in crate::skirmish) fn mark_ai_dead(&mut self, id: usize) {
        self.entities[id].ai.ai_dead = true;
        self.entities[id].set_effectively_dead(true);
        self.wake_ai_now(id);
    }

    /// AI constructor's NONE wake, after this actual module's handle allocation.
    pub(in crate::skirmish) fn construct_ai_module(&mut self, id: usize, registration: usize) {
        assert!(
            self.entities[id].ai.registration.is_none(),
            "multiple native AI interfaces"
        );
        self.entities[id].ai.registration = Some(registration);
        self.entities[id].ai.mood.next_check = 0;
        self.entities[id].ai.mood.offset_check = false;
        self.construct_ai_turret(id);
        self.initialize_locomotor_set(id);
        self.wake_update(id, registration, 1);
    }

    /// `AIStateMachine` notifyStateChanged -> wakeUpNow. Native ignores this
    /// inside its callback; the outer callback combines the retained child clocks.
    pub(in crate::skirmish) fn ai_state_changed(&mut self, id: usize) {
        self.wake_ai_now(id);
    }

    pub(in crate::skirmish) fn wake_ai_now(&mut self, id: usize) {
        if !self.entities[id].ai.in_update
            && let Some(registration) = self.entities[id].ai.registration
            && self.update_remaining_sleep(id, registration) > 1
        {
            self.wake_update(id, registration, 1);
        }
    }
}

#[cfg(test)]
mod tests;
