//! The 30 Hz simulation boundary. Commands execute between `begin_step` and `finish_step`.
use super::{Order, Skirmish, ground_movement, locomotor, module_updates, physical_ocl};

impl Skirmish {
    /// Advances one 30 Hz logic frame, independent of rendering speed.
    pub fn step(&mut self) {
        if self.begin_step() {
            self.finish_step();
        }
    }

    /// Opens the source logic frame through its script phase, before client commands.
    pub fn begin_step(&mut self) -> bool {
        self.clear_frame_events();
        if self.end_game_at.is_some_and(|frame| self.tick >= frame) {
            return false;
        }
        self.logic_update = true;
        self.tick = self.tick.saturating_add(1);
        self.presentation.advance_radar(self.tick);
        self.expire_crates();
        self.presentation.advance_feedback(self.tick);
        self.refresh_occupancy();
        self.update_bridge_states();
        self.update_map_scripts();
        self.update_opponent_scripts();
        self.update_dynamic_water();
        true
    }

    /// Completes the opened logic frame after its ordered client commands.
    pub fn finish_step(&mut self) {
        self.update_repair_markers();
        self.update_sales();
        self.update_power();
        self.refresh_occupancy();
        let physics_count = self.entities.len();
        self.update_physics(physics_count);
        self.update_attachments();
        self.update_projectile_streams();
        self.update_deaths(physics_count);
        // AIUpdate runs PHASE_INITIAL; AutoHealBehavior uses PHASE_NORMAL.
        self.run_object_updates();
        self.update_ground_contacts();
        self.update_deaths(self.entities.len());
        // GameLogic finishes object update phases before AI::update services
        // queued paths, then PlayerList updates the computer players.
        self.process_path_service();
        self.update_map_build_lists();
        self.update_opponent();
        self.update_academy();
        self.update_native_money_buckets();
        self.update_visibility();
        self.process_update_destruction();
        self.update_direct_weapon_damage();
        if !self.is_shell() {
            self.update_victory();
        }
        self.expire_hacked();
        self.expire_default_disabled();
        self.expire_emp();
        self.expire_paralysis();
        self.logic_update = false;
    }

    pub(super) fn update_physics(&mut self, count: usize) {
        // GameLogic's object list excludes finalized objects. Keep stable IDs
        // for references, but visit that live list once instead of streaming
        // the retained object history through each physics phase. New objects
        // remain outside this frame's count, and callbacks may still delete an
        // entry, so each phase retains its current-state admission checks.
        let objects: Vec<_> = self.entities[..count]
            .iter()
            .enumerate()
            .filter_map(|(id, actor)| actor.exists().then_some(id))
            .collect();
        // Source update phases run every AI before any PhysicsBehavior.
        for &id in &objects {
            // Native projectile controls and Physics are owned by the shared heap.
            if !self.entities[id].exists()
                || self.registered_physics(id)
                || self.entities[id].projectile_flight.is_some()
            {
                continue;
            }
            self.update_dead_ground(id);
        }
        for &id in &objects {
            // Native projectile controls and Physics are owned by the shared heap.
            if !self.entities[id].exists()
                || self.registered_physics(id)
                || self.entities[id].projectile_flight.is_some()
            {
                continue;
            }
            let actor = &mut self.entities[id];
            let unit = &self.catalog[actor.type_index];
            if actor.complete()
                && actor.contained_by().is_none()
                && actor.active_locomotor(unit).ground.is_some()
                && !actor.live_physics_active()
                && !actor.disabled_held()
            {
                locomotor::integrate_ground(actor, unit, self.tick);
                self.update_position_claim(id);
                self.observe_ground_partition(id);
            }
        }
        for &id in &objects {
            // Native projectile controls and Physics are owned by the shared heap.
            if !self.entities[id].exists()
                || self.registered_physics(id)
                || self.entities[id].projectile_flight.is_some()
            {
                continue;
            }
            if self.entities[id].complete() && self.entities[id].contained_by().is_none() {
                self.integrate_flight(id);
                self.integrate_aircraft_taxi_height(id);
                self.integrate_chinook(id);
                self.clip_chinook(id);
                if self.entities[id].chinook.is_some() || self.entities[id].flight.is_some() {
                    self.update_position_claim(id);
                    self.observe_ground_partition(id);
                }
            }
        }
        for &id in &objects {
            // Native projectile controls and Physics are owned by the shared heap.
            if !self.entities[id].exists()
                || self.registered_physics(id)
                || self.entities[id].projectile_flight.is_some()
            {
                continue;
            }
            self.integrate_death_body(id);
            self.integrate_live_physics(id);
            self.integrate_physical_object(id);
        }
    }

    pub(super) fn clear_frame_events(&mut self) {
        self.presentation.begin_frame(self.tick);
        self.spectre_selections.clear();
        self.spawn_selection_events.clear();
        self.deselected_objects.clear();
    }

    pub(super) fn update_order(&mut self, id: usize) {
        if self.entities[id].ai_busy() {
            return;
        }
        if self.entities[id].unmanned() {
            return;
        }

        match self.entities[id].ai.order {
            Order::Enter(carrier) => self.update_enter(id, carrier),
            Order::ExitContainer => self.update_container_exit(id),
            Order::HackInternet => self.update_hacking(id),
            Order::Idle => self.acquire_target(id),
            Order::Move(goal) => {
                let locomotor =
                    self.entities[id].active_locomotor(&self.catalog[self.entities[id].type_index]);
                let complete = if locomotor.ground.is_some() || locomotor.flight.is_some() {
                    !matches!(
                        self.update_primary_ground_move(id),
                        ground_movement::MoveResult::Continue
                    )
                } else {
                    self.travel_to(id, goal, 0.1)
                };
                if complete {
                    self.entities[id].ai.ignored_producer = None;
                    if self.entities[id].cleaning_area().is_some() {
                        self.cleanup_order(id, Order::Idle);
                    } else {
                        // AIStates.cpp686 returns to Idle without a new command;
                        // independent SpecialAbility state survives this move.
                        self.set_ai_order(id, Order::Idle);
                    }
                }
            }
            Order::Exit(_) | Order::FollowPath => self.update_native_follow_path(id),
            Order::CleanHazard(target) => self.update_cleanup_attack(id, target),
            Order::FireAt { .. } => self.update_fire_position(id),
            Order::Attack(target) => {
                if !self.update_attack(id, target) {
                    self.set_order(id, Order::Idle);
                }
            }
            Order::AttackMove(goal) => self.update_attack_move(id, goal),
            Order::AttackArea => self.update_attack_area(id),
            Order::Guard(goal) => self.update_guard(id, goal),
            Order::Build(building) => self.update_construction(id, building),
            Order::Repair(building) => self.update_repair(id, building),
            Order::RepairAt(pad) => self.update_repair_pad(id, pad),
            Order::Harvest(supply) => self.update_harvest(id, supply),
            Order::ReturnSupply => self.update_dropoff(id),
        }
    }

    pub(super) fn update_ground_locomotor(&mut self, id: usize) -> u32 {
        if self.catalog[self.entities[id].type_index]
            .kind_of
            .iter()
            .any(|kind| kind == "IMMOBILE")
        {
            return module_updates::FOREVER;
        }
        self.select_surface_locomotor(id);
        let actor = &self.entities[id];
        if actor.is_ai_dead()
            && !actor
                .active_locomotor(&self.catalog[actor.type_index])
                .works_when_dead
        {
            return 1;
        }
        if self.entities[id].ai.motion.follows_path() {
            if self.entities[id].ai.ground_path.is_none() {
                // POSITION_ON_PATH cannot generate forces while waiting for its path.
                return module_updates::FOREVER;
            }
            self.sample_ground_path_force(id);
        }
        self.sample_climb_terrain(id);
        let terrain = physical_ocl::transform::TerrainContext {
            terrain: self.projectile_terrain.as_ref(),
            layers: &self.movement_terrain,
            height: self.object_transform(id).0[2],
        };
        let mass = self.object_physics_mass(id);
        let actor = &mut self.entities[id];
        let unit = &self.catalog[actor.type_index];
        if !actor.complete() {
            return 1;
        }
        if actor.active_locomotor(unit).ground.is_some() {
            match actor.ai.motion.take_request() {
                Some(_) if actor.physics_stunned() => {}
                Some(locomotor::GroundRequest::Path(_)) if actor.disabled_held() => {
                    locomotor::maintain_ground(actor, self.tick);
                }
                Some(locomotor::GroundRequest::Path(goal)) => {
                    let surfaces = actor.active_locomotor(unit).legal_surfaces;
                    let layer = actor.layer;
                    let mass = mass.unwrap_or_else(|| {
                        actor
                            .active_locomotor(unit)
                            .ground
                            .as_ref()
                            .expect("ground rules")
                            .mass
                    });
                    locomotor::move_ground(
                        actor,
                        unit,
                        &goal,
                        mass,
                        self.tick,
                        &terrain,
                        |point| {
                            self.movement_terrain
                                .valid_movement_on(layer, point, surfaces)
                        },
                    );
                }
                Some(locomotor::GroundRequest::Angle(angle)) => {
                    locomotor::turn_ground_angle(actor, unit, angle, self.tick, &terrain);
                }
                None => locomotor::maintain_ground(actor, self.tick),
            }
        }
        if actor.active_locomotor(unit).wander_length.is_some() {
            let threshold = actor.active_locomotor(unit).airborne_targeting_height;
            let airborne = self.height_above_ground(id) > threshold;
            self.entities[id].set_airborne_target(airborne);
        }
        self.drain_ai_physics_force_wake(id);
        let actor = &self.entities[id];
        if actor
            .active_locomotor(&self.catalog[actor.type_index])
            .ground
            .is_some()
            && !actor.ai.motion.has_goal()
            && !actor.ai.blocking.blocked
        {
            module_updates::FOREVER
        } else {
            1
        }
    }
}
