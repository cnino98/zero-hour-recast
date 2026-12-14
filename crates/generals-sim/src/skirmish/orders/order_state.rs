//! Order transitions across AI, drawable, locomotor and weapon state.
use crate::skirmish::{
    Entity, ModelConditions, Order, Skirmish, ai_goals, combat, economy, ground_movement, weapons,
};

impl Skirmish {
    pub(in crate::skirmish) fn ready_actor(&self, id: usize) -> Result<&Entity, &'static str> {
        if self.end_game_at.is_some() {
            return Err("Match has ended; restart to play again");
        }
        self.active_actor(id)
    }

    // ScriptActions disables human input at victory/defeat; GameLogic still
    // updates objects and player AI until ScriptEngine's end-game timer expires.
    pub(in crate::skirmish) fn active_actor(&self, id: usize) -> Result<&Entity, &'static str> {
        self.entities
            .get(id)
            .filter(|entity| {
                entity.complete() && !entity.unmanned() && entity.contained_by().is_none()
            })
            .ok_or("Object is dead, unfinished or missing")
    }

    pub(in crate::skirmish) fn set_order(&mut self, id: usize, order: Order) {
        self.set_order_state(id, order, true, None);
    }

    pub(in crate::skirmish) fn set_ai_order(&mut self, id: usize, order: Order) {
        self.set_order_state(id, order, false, None);
    }

    pub(in crate::skirmish) fn set_order_state(
        &mut self,
        id: usize,
        order: Order,
        cancel_abilities: bool,
        goal_position: Option<[f32; 3]>,
    ) {
        self.set_order_state_from(id, order, cancel_abilities, goal_position, None);
    }

    pub(in crate::skirmish) fn set_order_state_from(
        &mut self,
        id: usize,
        order: Order,
        cancel_abilities: bool,
        goal_position: Option<[f32; 3]>,
        command_source: Option<i32>,
    ) {
        if let Some(ground_move) =
            self.prepare_order_state(id, order, cancel_abilities, goal_position, command_source)
        {
            self.enter_order_state(id, order, ground_move);
        }
    }

    pub(in crate::skirmish) fn prepare_order_state(
        &mut self,
        id: usize,
        order: Order,
        cancel_abilities: bool,
        goal_position: Option<[f32; 3]>,
        command_source: Option<i32>,
    ) -> Option<bool> {
        if self.entities[id].ai.command.locked
            || matches!(
                self.entities[id].ai.command.main_state,
                ai_goals::MainState::Dead
            )
        {
            return None;
        }
        self.stop_move_audio(id);
        self.cancel_hacking(id);
        self.exit_hunt(id);
        self.exit_guard_tunnel(id);
        self.exit_rappel(id);
        self.exit_native_follow_path(id);
        self.exit_chinook_phase(id);
        self.exit_aircraft_phase(id);
        if self.entities[id].ai.dozer.is_some() {
            self.entities[id].drawable.model_conditions.constructing = false;
        }
        self.exit_waypoint_state(id);
        self.exit_repulsor_state(id);
        self.exit_attack_move(id);
        self.exit_native_attack(id);
        self.entities[id].ai.advance_command_revision();
        self.entities[id].ai.primary.sleep_until = 0;
        if !matches!(order, Order::Attack(_)) {
            self.entities[id].ai.attack_context.forced = false;
        }
        if !matches!(order, Order::AttackArea) {
            self.entities[id].ai.command.attack_area = None;
        }
        self.record_ai_order_goal(id, order);
        if let Some(position) = goal_position {
            self.set_ai_goal_position(id, position);
            if matches!(order, Order::Move(_)) {
                self.entities[id].ai.command.move_to.position = position;
            }
        }
        self.entities[id].ai.guard.retaliating = false;
        let previous = self.entities[id].ai.order;
        self.entities[id]
            .maintenance
            .ordered(self.tick, previous, order);
        let locomotor =
            self.entities[id].active_locomotor(&self.catalog[self.entities[id].type_index]);
        let ground_move = (locomotor.ground.is_some() || locomotor.flight.is_some())
            && (matches!(previous, Order::Move(_)) || matches!(order, Order::Move(_)));
        if !ground_move {
            self.entities[id].ai.path_request.cancel();
        }
        self.entities[id].ai.command.attack_approach = None;
        if let Some(flight) = &mut self.entities[id].flight {
            flight.ordered();
        }
        self.entities[id].ai.command.ability_goal = None;
        if let Some(source) = command_source {
            self.set_last_command_source(id, source);
            self.entities[id].ai.command.from_ai = source == ai_goals::COMMAND_FROM_AI;
        }
        self.container_notifications(id, order);
        self.reset_garrison_aim(id);
        if cancel_abilities {
            self.cancel_order_abilities(id, order);
        }
        self.clear_temporary(id);
        self.cancel_docking(id);
        self.entities[id].reset_order_state(order, ground_move);
        Some(ground_move)
    }

    fn cancel_order_abilities(&mut self, id: usize, order: Order) {
        if !matches!(order, Order::Attack(_) | Order::FireAt { .. })
            && matches!(self.entities[id].weapon_set.lock, weapons::Lock::Temporary)
        {
            self.entities[id].weapon_set.lock = weapons::Lock::None;
        }
    }

    pub(in crate::skirmish) fn enter_order_state(
        &mut self,
        id: usize,
        order: Order,
        ground_move: bool,
    ) {
        if !ground_move {
            self.reserve_goal(id, self.entities[id].position);
        }
        self.ai_state_changed(id);
        if ground_move
            && matches!(order, Order::Move(_))
            && matches!(
                self.enter_primary_ground_move(id),
                ground_movement::MoveResult::Failure
            )
        {
            self.entities[id].ai.order = Order::Idle;
            self.enter_primary_idle(id);
        }
        match order {
            Order::Idle => self.enter_primary_idle(id),
            Order::Harvest(source) => {
                self.enter_docking(id, economy::DockTarget::Warehouse(source));
            }
            Order::ReturnSupply => {
                if let Some(object) = self.entities[id].ai.command.goal_object {
                    self.enter_docking(id, economy::DockTarget::Center(object));
                } else {
                    self.set_ai_order(id, Order::Idle);
                }
            }
            Order::RepairAt(object) => self.enter_docking(id, economy::DockTarget::Repair(object)),
            Order::Enter(carrier) => {
                if !self.enter_native_enter(id, carrier) {
                    self.set_ai_order(id, Order::Idle);
                }
            }
            Order::AttackMove(_) => {
                if !self.enter_attack_move(id) {
                    self.set_ai_order(id, Order::Idle);
                }
            }
            Order::Attack(target) => {
                if !self.enter_native_attack(id, combat::attack::Goal::Object(target)) {
                    self.entities[id].ai.order = Order::Idle;
                    self.enter_primary_idle(id);
                }
            }
            Order::FireAt { .. } => {
                let position = self.entities[id].ai.command.goal_position;
                if !self.enter_native_attack(id, combat::attack::Goal::Position(position)) {
                    self.entities[id].ai.order = Order::Idle;
                    self.enter_primary_idle(id);
                }
            }
            _ => {}
        }
    }
}

impl Entity {
    fn reset_order_state(&mut self, order: Order, ground_move: bool) {
        self.ai.reset_for_order(order, ground_move);
        self.drawable
            .model_conditions
            .set_flag(ModelConditions::MOVING, false);
        self.drawable.model_conditions.constructing = false;
        self.weapon_set.weapons[self.weapon_set.current].max_shots = None;
    }
}
