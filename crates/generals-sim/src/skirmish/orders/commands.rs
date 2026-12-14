//! Move, attack and stop command admission and dispatch.
use crate::skirmish::{Order, Skirmish, ai_dispatch, ai_goals, combat};

impl Skirmish {
    /// # Errors
    /// Rejects dead/unfinished/immobile actors and blocked or unreachable destinations.
    pub fn move_to(&mut self, id: usize, position: [f32; 2]) -> Result<(), &'static str> {
        self.move_to_world(id, [position[0], position[1], self.ground_height(position)])
    }

    /// Issue the original picked world-space destination including bridge height.
    /// # Errors
    /// Rejects unavailable actors and invalid destinations.
    pub fn move_to_world(&mut self, id: usize, position: [f32; 3]) -> Result<(), &'static str> {
        self.ready_actor(id)?;
        if position.iter().any(|value| !value.is_finite()) {
            return Err("Destination is not finite");
        }
        if self.native_subclass_command(
            id,
            ai_dispatch::stored_command::Command {
                source: ai_goals::COMMAND_FROM_PLAYER,
                kind: ai_dispatch::stored_command::Kind::Move(position),
            },
        ) {
            return Ok(());
        }
        self.dozer_player_command(id);
        self.set_last_command_source(id, ai_goals::COMMAND_FROM_PLAYER);
        let result = self.move_to_ordinary_world(id, position);
        self.finish_dozer_player_command(id);
        result
    }

    fn move_to_ordinary_world(
        &mut self,
        id: usize,
        position: [f32; 3],
    ) -> Result<(), &'static str> {
        self.refresh_occupancy();
        let adjusted = self
            .adjusted_destination_world(id, position)
            .ok_or("Destination is blocked or unreachable")?;
        self.begin_move_world(id, adjusted)?;
        self.assault_command(id, Order::Move([adjusted[0], adjusted[1]]));
        Ok(())
    }

    pub(in crate::skirmish) fn begin_move_world(
        &mut self,
        id: usize,
        position: [f32; 3],
    ) -> Result<(), &'static str> {
        self.active_actor(id)?;
        self.begin_move_ordinary_world(id, position)
    }

    fn begin_move_ordinary_world(
        &mut self,
        id: usize,
        world: [f32; 3],
    ) -> Result<(), &'static str> {
        if self.native_subclass_command(
            id,
            ai_dispatch::stored_command::Command {
                source: self.entities[id].ai.command.last_command_source,
                kind: ai_dispatch::stored_command::Kind::Move(world),
            },
        ) {
            return Ok(());
        }
        let position = [world[0], world[1]];
        let actor = self.active_actor(id)?;
        if self.catalog[actor.type_index].speed <= 0.0 || actor.disabled_held() {
            return Err("This object cannot move");
        }
        let locomotor = actor.active_locomotor(&self.catalog[actor.type_index]);
        if locomotor.ground.is_some() || locomotor.flight.is_some() {
            self.set_order_state(id, Order::Move(position), true, Some(world));
            if self.move_destination_adjusts(id) {
                let layer = self.movement_goal_layer(id, position);
                self.reserve_goal_on(id, position, layer);
            }
            return Ok(());
        }
        let mut path = self
            .movement_path(id, actor.position, position)
            .ok_or("Destination is blocked or unreachable")?;
        let goal = *path.optimized.back().ok_or("Path has no destination")?;
        path.optimized.pop_front();
        // Keep the requested float goal separately. Ordinary ground paths end
        // at their native grid node; quick paths retain the requested endpoint.
        self.set_order(id, Order::Move(position));
        self.set_ai_goal_position(id, world);
        self.entities[id].ai.command.move_to.position = world;
        let actor = &mut self.entities[id];
        // Replacing an exit state ends movement; source onExit/friend_endingMove
        // releases its ignored obstacle at the next logic update.
        actor.ai.ignored_producer = None;
        actor.ai.path = path;
        actor.ai.path_goal = Some(goal.cell);
        actor.ai.path_endpoint = Some(position);
        actor.ai.order = Order::Move(position);
        actor.ai.action_frames = 0.0;
        self.install_ground_path(id);
        self.reserve_goal(id, position);
        Ok(())
    }

    /// # Errors
    /// Rejects noncombatants, friendly/dead targets and invalid object IDs.
    pub fn attack(&mut self, id: usize, target: usize) -> Result<(), &'static str> {
        self.attack_command(id, target, false, false)
    }

    /// Orders a source force attack, including nonenemy targets.
    /// # Errors
    /// Rejects invalid actors, hidden/dead targets, or unavailable weapons.
    pub fn force_attack(&mut self, id: usize, target: usize) -> Result<(), &'static str> {
        self.attack_command(id, target, false, true)
    }

    pub(in crate::skirmish) fn attack_from_ai(
        &mut self,
        id: usize,
        target: usize,
    ) -> Result<(), &'static str> {
        self.active_actor(id)?;
        self.entities[id].ai.command.from_ai = true;
        self.set_last_command_source(id, ai_goals::COMMAND_FROM_AI);
        self.entities[id].ai.attack_context.forced = false;
        self.attack_object(id, target)
    }

    fn attack_command(
        &mut self,
        id: usize,
        target: usize,
        from_ai: bool,
        forced: bool,
    ) -> Result<(), &'static str> {
        self.ready_actor(id)?;
        let victim = self.entities.get(target).ok_or("Target does not exist")?;
        if id == target
            || !victim.alive()
            || victim.masked()
            || !(from_ai || forced || self.player_attack_relationship(id, target))
        {
            return Err("Target relationship does not permit this attack");
        }
        if !self.attack_target_reachable_mode(id, target, forced) {
            return Err("This weapon set cannot reach that target");
        }
        let source = if from_ai {
            ai_goals::COMMAND_FROM_AI
        } else {
            ai_goals::COMMAND_FROM_PLAYER
        };
        if !from_ai {
            self.dozer_player_command(id);
        }
        if self.entities[id].chinook.is_some()
            || self.entities[id].aircraft.is_some()
            || self.catalog[self.entities[id].type_index]
                .behavior
                .hacking
                .is_some()
        {
            self.native_attack_goal_from(
                id,
                combat::attack::Goal::Object(target),
                i32::MAX.unsigned_abs(),
                source,
                forced,
            );
            if !from_ai {
                self.finish_dozer_player_command(id);
            }
            return Ok(());
        }
        self.entities[id].ai.command.from_ai = from_ai;
        self.set_last_command_source(id, source);
        self.entities[id].ai.attack_context.forced = forced;
        if !from_ai && !self.entities[id].behaviors.spawns.is_empty() {
            let slaves = self.group_spawn_attack(id, target, source);
            if self.entities[id].ai.registration.is_some() {
                self.native_attack_goal_from(
                    id,
                    combat::attack::Goal::Object(target),
                    i32::MAX.unsigned_abs(),
                    source,
                    forced,
                );
            }
            self.finish_dozer_player_command(id);
            return if slaves || self.entities[id].ai.attack.is_some() {
                Ok(())
            } else {
                Err("No spawned weapon can reach that target")
            };
        }
        if self.transport_ai(id) || self.entities[id].chinook.is_some() {
            self.native_attack_goal_from(
                id,
                combat::attack::Goal::Object(target),
                i32::MAX.unsigned_abs(),
                source,
                forced,
            );
            if !from_ai {
                self.finish_dozer_player_command(id);
            }
            return Ok(());
        }
        let passengers = self.order_container_attack(id, target);
        self.assault_command_from(id, Order::Attack(target), None, source, forced);
        let result = self.attack_object(id, target);
        if result.is_ok() {
            self.entities[id].ai.command.from_ai = from_ai;
        }
        if from_ai {
            self.worker_drop_mine_clearing_cargo(id);
        } else {
            self.finish_dozer_player_command(id);
        }
        if passengers { Ok(()) } else { result }
    }

    pub(in crate::skirmish) fn attack_object(
        &mut self,
        id: usize,
        target: usize,
    ) -> Result<(), &'static str> {
        self.active_actor(id)?;
        let victim = self.entities.get(target).ok_or("Target does not exist")?;
        if id == target
            || !victim.alive()
            || victim.masked()
            || !self.attack_relationship(id, target)
        {
            return Err("Choose a living enemy target");
        }
        // WeaponSet tests every allocated damage weapon before selecting a slot.
        if !(0..3).any(|slot| self.weapon_available(id, slot)) {
            return Err("This object has no weapon");
        }
        if !self.weapon_target_reachable(id, target) {
            return Err("This weapon set cannot reach that target");
        }
        self.set_order(id, Order::Attack(target));
        Ok(())
    }

    /// # Errors
    /// Rejects objects that cannot accept an order.
    pub fn stop(&mut self, id: usize) -> Result<(), &'static str> {
        self.ready_actor(id)?;
        self.dozer_player_command(id);
        self.set_last_command_source(id, ai_goals::COMMAND_FROM_PLAYER);
        self.stop_garrison(id);
        let result = self.stop_actor(id);
        self.finish_dozer_player_command(id);
        if result.is_ok() {
            self.delay_group_stealth_acquisition(id);
        }
        self.group_spawn_idle(id, ai_goals::COMMAND_FROM_PLAYER);
        result
    }

    pub(in crate::skirmish) fn stop_actor(&mut self, id: usize) -> Result<(), &'static str> {
        self.active_actor(id)?;
        if self.entities[id].chinook.is_some()
            || self.entities[id].aircraft.is_some()
            || self.catalog[self.entities[id].type_index]
                .behavior
                .hacking
                .is_some()
        {
            self.native_idle_from(id, self.entities[id].ai.command.last_command_source);
            return Ok(());
        }
        self.assault_command(id, Order::Idle);
        if self.entities[id].ai.command.last_command_source == ai_goals::COMMAND_FROM_PLAYER
            && self.entities[id].ai.supply.constructed()
            && !self.worker_interface(id)
        {
            self.entities[id].ai.supply.force_busy = true;
        }
        self.set_order(id, Order::Idle);
        self.clear_ai_goal(id);
        Ok(())
    }

    /// Shared target admission for client location-command translation.
    #[must_use]
    pub fn command_point_on_map(&self, point: [f32; 2]) -> bool {
        self.cell_at(point).is_some()
    }
}
