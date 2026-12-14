//! Main AI state-machine goal snapshots, separate from nested movement goals.
//! SH `StateMachine::internalSetGoalObject` and `AIUpdateInterface::private*`.
use crate::skirmish::AIRBORNE_HEIGHT_GRAVITY_FACTOR;
use crate::skirmish::{Entity, Order, Skirmish};

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) enum MainState {
    Active,
    Repulsors,
    WanderInPlace,
    Wander,
    Panic,
    Busy,
    Hunt,
    GuardTunnel,
    Rappel,
    Chinook,
    Jet,
    HackInternet,
    FaceObject { can_turn_in_place: bool },
    FacePosition { can_turn_in_place: bool },
    Dead,
}

/// Core GameCommon.h `CommandSourceType` values retained as native Int.
pub(in crate::skirmish) const COMMAND_FROM_PLAYER: i32 = 0;
pub(in crate::skirmish) const COMMAND_FROM_SCRIPT: i32 = 1;
pub(in crate::skirmish) const COMMAND_FROM_AI: i32 = 2;
pub(in crate::skirmish) const COMMAND_FROM_DOZER: i32 = 3;

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct MoveDestination {
    pub(in crate::skirmish) sound_active: bool,
    pub(in crate::skirmish) position: [f32; 3],
    pub(in crate::skirmish) adjusts: bool,
    pub(in crate::skirmish) waiting: bool,
    pub(in crate::skirmish) path_goal: [f32; 3],
    pub(in crate::skirmish) path_timestamp: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(in crate::skirmish) struct Command {
    pub(in crate::skirmish) locked: bool,
    pub(in crate::skirmish) main_state: MainState,
    pub(in crate::skirmish) last_command_source: i32,
    pub(in crate::skirmish) from_ai: bool,
    pub(in crate::skirmish) allowed_to_chase: bool,
    pub(in crate::skirmish) ability_goal: Option<usize>,
    pub(in crate::skirmish) goal_position: [f32; 3],
    pub(in crate::skirmish) goal_object: Option<usize>,
    pub(in crate::skirmish) move_to: MoveDestination,
    pub(in crate::skirmish) wander: [crate::skirmish::ai_dispatch::WaypointState; 2],
    pub(in crate::skirmish) repulsor: crate::skirmish::ai_dispatch::RepulsorState,
    pub(in crate::skirmish) ai_group: Option<u32>,
    pub(in crate::skirmish) formation_id: Option<u32>,
    pub(in crate::skirmish) formation_offset: [f32; 2],
    pub(in crate::skirmish) formation_speed: Option<f32>,
    pub(in crate::skirmish) desired_speed: f32,
    pub(in crate::skirmish) attack_approach: Option<crate::skirmish::ground_movement::Approach>,
    pub(in crate::skirmish) attack_area: Option<crate::skirmish::ai::AttackAreaState>,
    pub(in crate::skirmish) path_extra_distance: f32,
}

impl Command {
    pub(in crate::skirmish) const fn set_goal_position(&mut self, position: [f32; 3]) {
        if !self.locked {
            self.goal_position = position;
        }
    }

    pub(in crate::skirmish) const fn set_goal_object(&mut self, target: usize, position: [f32; 3]) {
        if !self.locked {
            self.goal_object = Some(target);
            self.goal_position = position;
        }
    }

    pub(in crate::skirmish) const fn clear_goal(&mut self) {
        if !self.locked {
            self.goal_object = None;
            self.goal_position = [0.0; 3];
        }
    }

    pub(in crate::skirmish) const fn new() -> Self {
        Self {
            locked: false,
            main_state: MainState::Active,
            last_command_source: COMMAND_FROM_AI,
            from_ai: true,
            allowed_to_chase: false,
            ability_goal: None,
            goal_position: [0.0; 3],
            goal_object: None,
            wander: [
                crate::skirmish::ai_dispatch::WaypointState::new(),
                crate::skirmish::ai_dispatch::WaypointState::new(),
            ],
            repulsor: crate::skirmish::ai_dispatch::RepulsorState::new(),
            move_to: MoveDestination {
                sound_active: false,
                position: [0.0; 3],
                adjusts: true,
                waiting: false,
                path_goal: [0.0; 3],
                path_timestamp: 0,
            },
            ai_group: None,
            formation_id: None,
            formation_offset: [0.0; 2],
            formation_speed: None,
            desired_speed: f32::MAX,
            attack_approach: None,
            attack_area: None,
            path_extra_distance: 0.0,
        }
    }
}

impl Entity {
    /// Original main state-machine goal used by Listening Outpost route display.
    #[must_use]
    pub const fn ai_goal_position(&self) -> [f32; 3] {
        self.ai.command.goal_position
    }
}

impl Skirmish {
    /// `WeaponSet::getAbleToAttackObject` normal player relationship gate.
    #[must_use]
    pub fn player_attack_relationship(&self, id: usize, target: usize) -> bool {
        let Some(victim) = self.entities.get(target) else {
            return false;
        };
        if self.entities.get(id).is_none() {
            return false;
        }
        let relationship = self.object_relationship(id, target);
        relationship == 0
            || relationship != 2
                && (victim.script_targetable()
                    || self.catalog[victim.type_index]
                        .kind_of
                        .iter()
                        .any(|kind| kind == "MINE"))
    }

    pub(in crate::skirmish) fn attack_relationship(&self, id: usize, target: usize) -> bool {
        self.entities
            .get(id)
            .is_some_and(|actor| actor.ai.command.from_ai || actor.ai.attack_context.forced)
            || self.player_attack_relationship(id, target)
    }

    pub(in crate::skirmish) fn copy_attack_command(&mut self, parent: usize, child: usize) {
        self.entities[child].ai.command.from_ai = self.entities[parent].ai.command.from_ai;
        self.entities[child].ai.command.last_command_source =
            self.entities[parent].ai.command.last_command_source;
        self.entities[child].ai.attack_context.forced =
            self.entities[parent].ai.attack_context.forced;
    }

    pub(in crate::skirmish) fn set_ai_goal_position(&mut self, id: usize, position: [f32; 3]) {
        self.entities[id].ai.command.set_goal_position(position);
    }

    pub(in crate::skirmish) fn set_ai_ground_goal(&mut self, id: usize, position: [f32; 2]) {
        self.set_ai_goal_position(id, [position[0], position[1], self.ground_height(position)]);
    }

    pub(in crate::skirmish) fn set_ai_goal_object(&mut self, id: usize, target: usize) {
        if self.entities[id].ai.command.locked {
            return;
        }
        let position = self.object_position(target);
        self.entities[id]
            .ai
            .command
            .set_goal_object(target, position);
    }

    pub(in crate::skirmish) fn clear_ai_goal(&mut self, id: usize) {
        self.entities[id].ai.command.clear_goal();
    }

    pub(in crate::skirmish) fn record_ai_order_goal(&mut self, id: usize, order: Order) {
        if self.entities[id].ai.command.locked {
            return;
        }
        match order {
            Order::Move(position)
            | Order::AttackMove(position)
            | Order::FireAt { position, .. } => {
                self.entities[id].ai.command.goal_object = None;
                self.set_ai_ground_goal(id, position);
                if matches!(order, Order::Move(_)) {
                    self.entities[id].ai.command.move_to.adjusts = true;
                    self.entities[id].ai.command.move_to.position =
                        self.entities[id].ai.command.goal_position;
                }
            }
            Order::Exit(position) => {
                self.entities[id].ai.command.goal_object = None;
                self.set_ai_goal_position(id, position);
            }
            Order::Attack(target) | Order::Enter(target) | Order::RepairAt(target) => {
                self.set_ai_goal_object(id, target);
            }
            Order::CleanHazard(target) => {
                if let Some(field) = self.hazards.iter().find(|field| field.id == target) {
                    self.set_ai_goal_position(id, field.position);
                }
            }
            // These commands clear the main machine. Guard's saved center and
            // special-ability targets belong to independent update/state data.
            Order::Guard(_) | Order::AttackArea | Order::FollowPath | Order::HackInternet => {
                self.clear_ai_goal(id);
            }
            Order::ExitContainer => {
                self.clear_ai_goal(id);
                if let Some(carrier) = self.entities[id].containment.exit_at {
                    self.set_ai_goal_object(id, carrier);
                }
            }
            // Internal state completion retains the goal. Explicit aiIdle
            // callbacks clear it separately. Dozer and supply task machines
            // replace it only when they issue their actual move/dock callback.
            Order::Idle
            | Order::Build(_)
            | Order::Repair(_)
            | Order::Harvest(_)
            | Order::ReturnSupply => {}
        }
    }
}

#[cfg(test)]
mod tests;

impl Skirmish {
    /// `AIUpdate::setGoalPositionClipped` preserves Z and only bounds PLAYER XY.
    pub(in crate::skirmish) fn clipped_ai_goal_position(
        &self,
        id: usize,
        mut position: [f32; 3],
        source: i32,
    ) -> [f32; 3] {
        if source == COMMAND_FROM_PLAYER {
            let mut fudge = self.layout.partition_cell_size * 0.5;
            let actor = &self.entities[id];
            if self.attack_kind(id, "AIRCRAFT")
                && self.height_above_ground(id) > AIRBORNE_HEIGHT_GRAVITY_FACTOR * self.gravity
                && let Some(flight) = &actor
                    .active_locomotor(&self.catalog[actor.type_index])
                    .flight
            {
                fudge = fudge.max(flight.preferred_height);
            }
            for (axis, coordinate) in position.iter_mut().enumerate().take(2) {
                if *coordinate < self.playable_extent[0][axis] + fudge {
                    *coordinate = self.playable_extent[0][axis] + fudge;
                }
                if *coordinate > self.playable_extent[1][axis] - fudge {
                    *coordinate = self.playable_extent[1][axis] - fudge;
                }
            }
        }
        position
    }
}
