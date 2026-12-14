//! SH 2bfaea60 AITNGuard.cpp / AIStates.cpp6945: native tunnel-defense machine.
use crate::skirmish::{
    Order, Skirmish,
    ai_goals::{COMMAND_FROM_AI, MainState},
    combat::{attack::Goal, targeting},
};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct State {
    phase: Phase,
    nemesis: Option<usize>,
    goal: Option<usize>,
    entry: Option<usize>,
    deadline: u32,
    next_scan: u32,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
enum Phase {
    Return,
    Idle,
    Inner,
    Outer,
    Crate,
    Aggressor,
}

enum Step {
    Continue(u32),
    Change(Phase),
}

impl Skirmish {
    pub(in crate::skirmish) fn native_guard_tunnel_from(&mut self, id: usize, source: i32) {
        if self.native_subclass_command(
            id,
            super::stored_command::Command {
                source,
                kind: super::stored_command::Kind::GuardTunnel,
            },
        ) || self.entities[id].ai.registration.is_none()
            || !self.native_ai_command_allowed(id)
            || self.attack_kind(id, "IMMOBILE")
            || self.attack_kind(id, "PROJECTILE")
        {
            return;
        }
        if self
            .prepare_order_state(id, Order::Idle, false, None, None)
            .is_none()
        {
            self.set_last_command_source(id, source);
            return;
        }
        self.tunnel_guard_goal(id, None);
        self.set_last_command_source(id, source);
        self.entities[id].ai.command.from_ai = source == COMMAND_FROM_AI;
        self.entities[id].ai.command.main_state = MainState::GuardTunnel;
        let mut state = State {
            phase: Phase::Idle,
            nemesis: None,
            goal: None,
            entry: None,
            deadline: 0,
            next_scan: 0,
        };
        // initDefaultState followed by explicit setState(RETURN), including both
        // native entry/exit calls and their random draws.
        let initialized = self
            .transition_tunnel_guard(id, &mut state, Phase::Return)
            .is_some()
            && self
                .transition_tunnel_guard(id, &mut state, Phase::Return)
                .is_some();
        self.entities[id].ai.tunnel_guard = Some(state);
        if initialized {
            self.ai_state_changed(id);
        } else {
            self.set_ai_order(id, Order::Idle);
        }
    }

    pub(in crate::skirmish) fn exit_guard_tunnel(&mut self, id: usize) {
        if let Some(mut state) = self.entities[id].ai.tunnel_guard.take() {
            self.exit_tunnel_guard_phase(id, &mut state);
        }
    }

    fn exit_tunnel_guard_phase(&mut self, id: usize, state: &mut State) {
        match state.phase {
            Phase::Return => {
                self.entities[id].ai.motion.end_move();
                self.entities[id].ai.ignored_producer = None;
                self.entities[id]
                    .ai
                    .motion
                    .set_allow_invalid_position(false);
                if let Some(entry) = state.entry.take() {
                    self.entities[entry].containment.waiting.remove(&id);
                }
            }
            Phase::Inner | Phase::Outer | Phase::Aggressor => {
                self.exit_native_attack(id);
                if matches!(state.phase, Phase::Aggressor)
                    && let Some(team) = self.team_membership.team_of(id)
                {
                    self.set_team_attack_target(team, None);
                }
            }
            Phase::Idle | Phase::Crate => {}
        }
    }

    pub(in crate::skirmish) fn update_guard_tunnel(&mut self, id: usize) -> u32 {
        if self.native_actor_out_of_ammo(id) && !self.attack_kind(id, "PROJECTILE") {
            self.set_ai_order(id, Order::Idle);
            return 1;
        }
        let Some(mut state) = self.entities[id].ai.tunnel_guard.take() else {
            return 1;
        };
        self.entities[id].ai.command.locked = true;
        let step = self.update_tunnel_guard_phase(id, &mut state);
        let result = match step {
            Step::Change(phase) => self.transition_tunnel_guard(id, &mut state, phase),
            Step::Continue(sleep) => {
                if matches!(state.phase, Phase::Return | Phase::Inner)
                    && self.tunnel_guard_aggressor(id)
                {
                    self.transition_tunnel_guard(id, &mut state, Phase::Aggressor)
                } else {
                    Some(sleep)
                }
            }
        };
        self.entities[id].ai.command.locked = false;
        self.entities[id].ai.tunnel_guard = Some(state);
        result.map_or_else(
            || {
                self.set_ai_order(id, Order::Idle);
                1
            },
            |sleep| sleep.max(1),
        )
    }

    fn transition_tunnel_guard(
        &mut self,
        id: usize,
        state: &mut State,
        mut phase: Phase,
    ) -> Option<u32> {
        // State::friend_checkForTransitions bounds immediate transition recursion.
        for _ in 0..19 {
            self.exit_tunnel_guard_phase(id, state);
            state.phase = phase;
            match self.enter_tunnel_guard_phase(id, state) {
                Step::Change(next) => phase = next,
                Step::Continue(sleep) => {
                    if matches!(phase, Phase::Return | Phase::Inner)
                        && self.tunnel_guard_aggressor(id)
                    {
                        phase = Phase::Aggressor;
                    } else {
                        return Some(sleep);
                    }
                }
            }
        }
        None
    }

    fn enter_tunnel_guard_phase(&mut self, id: usize, state: &mut State) -> Step {
        let now = self.update_frame();
        match state.phase {
            Phase::Return => {
                self.random_between(self.ai_rules.guard_return_scan_frames);
                if self.entities[id].contained_by().is_some() {
                    return Step::Change(Phase::Idle);
                }
                if let Some(target) = self.team_attack_target(id) {
                    state.nemesis = Some(target);
                    return Step::Change(Phase::Inner);
                }
                let Some(tunnel) = self.best_guard_tunnel(id, self.entities[id].position) else {
                    return Step::Change(Phase::Inner);
                };
                state.goal = Some(tunnel);
                self.tunnel_guard_goal(id, Some(tunnel));
                if self.can_enter(id, tunnel) {
                    self.entities[tunnel].containment.waiting.insert(id);
                    state.entry = Some(tunnel);
                }
                if self.enter_native_enter(id, tunnel) {
                    Step::Continue(1)
                } else {
                    Step::Change(Phase::Inner)
                }
            }
            Phase::Idle => {
                state.next_scan =
                    now.wrapping_add(self.random_between(self.ai_rules.guard_scan_frames));
                self.tunnel_guard_goal(id, None);
                Step::Continue(1)
            }
            Phase::Crate => {
                // checkForCrateToPickup clears the crate ID before looking it up
                // (AIUpdate.cpp893); the pinned crate branch always completes.
                Step::Change(Phase::Return)
            }
            Phase::Inner | Phase::Outer | Phase::Aggressor => {
                if matches!(state.phase, Phase::Aggressor)
                    && let Some(source) = self.entities[id].damage_state.retained_source
                {
                    state.nemesis = Some(source);
                }
                let Some(target) = state
                    .nemesis
                    .filter(|&target| self.entities[target].exists())
                else {
                    return Step::Change(next_attack_phase(state.phase));
                };
                let follow = matches!(state.phase, Phase::Aggressor);
                if follow {
                    self.update_tunnel_nemesis(self.entities[id].owner, target);
                }
                state.deadline = now.wrapping_add(self.ai_rules.guard_chase_frames);
                state.goal = Some(target);
                if self.enter_native_attack_follow(id, Goal::Object(target), follow) {
                    Step::Continue(1)
                } else {
                    Step::Change(next_attack_phase(state.phase))
                }
            }
        }
    }

    fn update_tunnel_guard_phase(&mut self, id: usize, state: &mut State) -> Step {
        match state.phase {
            Phase::Idle => self.update_tunnel_guard_idle(id, state),
            Phase::Return => {
                let target = self
                    .team_attack_target(id)
                    .or_else(|| self.current_tunnel_nemesis(self.entities[id].owner));
                if let Some(target) = target {
                    state.nemesis = Some(target);
                    Step::Change(Phase::Inner)
                } else if state
                    .goal
                    .is_some_and(|goal| self.update_enter_state(id, goal))
                {
                    Step::Continue(1)
                } else {
                    Step::Change(Phase::Idle)
                }
            }
            Phase::Inner | Phase::Outer | Phase::Aggressor => {
                self.update_tunnel_guard_attack(id, state)
            }
            Phase::Crate => Step::Change(Phase::Return),
        }
    }

    fn update_tunnel_guard_idle(&mut self, id: usize, state: &mut State) -> Step {
        let now = self.update_frame();
        if now < state.next_scan {
            return Step::Continue(state.next_scan - now);
        }
        state.next_scan = now.wrapping_add(self.ai_rules.guard_scan_frames);
        self.tunnel_guard_goal(id, None);
        if let Some(target) = self.find_tunnel_guard_target(id) {
            state.nemesis = Some(target);
            if self.entities[id].contained_by().is_some() {
                let Some(tunnel) = self.best_guard_tunnel(id, self.entities[target].position)
                else {
                    return Step::Change(Phase::Return);
                };
                // TunnelContain inherits OpenContain's always-available exit.
                self.exit_container_in_a_hurry(id, tunnel);
                return Step::Continue(1);
            }
            return Step::Change(Phase::Inner);
        }
        if self.entities[id].contained_by().is_none()
            && self
                .best_guard_tunnel(id, self.entities[id].position)
                .is_some()
        {
            Step::Change(Phase::Return)
        } else {
            Step::Continue(self.ai_rules.guard_scan_frames)
        }
    }

    fn update_tunnel_guard_attack(&mut self, id: usize, state: &mut State) -> Step {
        let owner = self.entities[id].owner;
        let nemesis = state
            .nemesis
            .filter(|&target| self.entities[target].exists());
        if matches!(state.phase, Phase::Inner) {
            let team = self.team_attack_target(id);
            if nemesis.is_none() {
                if let Some(target) = team.or_else(|| self.current_tunnel_nemesis(owner)) {
                    state.nemesis = Some(target);
                    state.deadline = self
                        .update_frame()
                        .wrapping_add(self.ai_rules.guard_chase_frames);
                    return Step::Continue(1);
                }
                // m_scanForEnemy is zeroed by MemoryPool::allocateBlockImplementation
                // and never written true (AITNGuard.h137 / GameMemory.cpp1708).
            } else if let (Some(nemesis), Some(target)) = (nemesis, team)
                && target != nemesis
            {
                self.update_tunnel_nemesis(owner, nemesis);
                state.nemesis = Some(target);
            }
        } else if matches!(state.phase, Phase::Outer) {
            if state
                .goal
                .is_none_or(|target| !self.entities[target].exists())
                && nemesis.is_none()
                && self.team_attacks_common_target(id)
            {
                state.goal = self.team_attack_target(id);
                return if state.goal.is_some_and(|target| {
                    self.enter_native_attack_follow(id, Goal::Object(target), false)
                }) {
                    Step::Continue(1)
                } else {
                    Step::Change(Phase::Crate)
                };
            }
        } else if self.native_attack_firing(id)
            && let Some(target) = nemesis
        {
            self.update_tunnel_nemesis(owner, target);
        }
        if self.update_frame() >= state.deadline
            || !state
                .goal
                .is_some_and(|target| self.update_native_attack(id, Goal::Object(target)))
        {
            Step::Change(next_attack_phase(state.phase))
        } else {
            Step::Continue(1)
        }
    }

    fn tunnel_guard_aggressor(&mut self, id: usize) -> bool {
        let Some(target) = self.entities[id].damage_state.last_attacker.take() else {
            return false;
        };
        self.entities[target].exists()
            && !self.entities[target].is_effectively_dead()
            && self.object_relationship(id, target) == 0
            && matches!(
                self.native_weapon_attack_result(
                    id,
                    Some(target),
                    self.object_position(target),
                    false,
                    COMMAND_FROM_AI
                ),
                targeting::Result::Possible | targeting::Result::PossibleAfterMoving
            )
    }

    // AIUpdate::friend_setGoalObject explicitly bypasses the primary lock.
    fn tunnel_guard_goal(&mut self, id: usize, target: Option<usize>) {
        let locked = self.entities[id].ai.command.locked;
        self.entities[id].ai.command.locked = false;
        if let Some(target) = target {
            self.set_ai_goal_object(id, target);
        } else {
            self.clear_ai_goal(id);
        }
        self.entities[id].ai.command.locked = locked;
    }

    fn best_guard_tunnel(&self, id: usize, position: [f32; 2]) -> Option<usize> {
        let mut best = None;
        let mut nearest = 0.0;
        for &tunnel in &self.tunnels[self.entities[id].owner].endpoints {
            if !self.entities[tunnel].exists() {
                continue;
            }
            let distance = crate::skirmish::movement::distance_squared(
                position,
                self.entities[tunnel].position,
            );
            if best.is_none() || distance < nearest {
                best = Some(tunnel);
                nearest = distance;
            }
        }
        best
    }

    fn find_tunnel_guard_target(&mut self, id: usize) -> Option<usize> {
        if self.team_attacks_common_target(id)
            && let Some(target) = self.team_attack_target(id)
        {
            return Some(target);
        }
        let owner = self.entities[id].owner;
        if let Some(target) = self.current_tunnel_nemesis(owner) {
            return Some(target);
        }
        for tunnel in self.tunnels[owner].endpoints.clone() {
            if !self.entities[tunnel].exists() {
                continue;
            }
            if self.entities[tunnel].ai.registration.is_some()
                && let Some(target) = self.entities[tunnel]
                    .ai
                    .command
                    .goal_object
                    .filter(|&target| self.entities[target].exists())
                && self.object_relationship(id, target) == 0
            {
                return Some(target);
            }
            let damage = &self.entities[tunnel].damage_state;
            // ActiveBody retains only actual damage; InactiveBody has no retained
            // DamageInfo. Retained records have m_noEffect=false (Damage.h).
            if damage
                .retained_frame
                .wrapping_add(self.ai_rules.guard_scan_frames)
                > self.update_frame()
                && let Some(target) = damage
                    .retained_source
                    .filter(|&target| self.entities[target].exists())
                && self.object_relationship(id, target) == 0
                && matches!(
                    self.tunnel_guard_attack_result(id, target),
                    targeting::Result::Possible | targeting::Result::PossibleAfterMoving
                )
            {
                if let Some(team) = self.team_membership.team_of(id) {
                    self.set_team_attack_target(team, Some(target));
                }
                self.update_tunnel_nemesis(owner, target);
                return Some(target);
            }
        }
        None
    }
}

const fn next_attack_phase(phase: Phase) -> Phase {
    match phase {
        Phase::Inner => Phase::Outer,
        Phase::Outer => Phase::Crate,
        _ => Phase::Return,
    }
}
