//! Foundation placement, building assistance, production queues and harvesting.
use crate::skirmish::{
    Kind, Order, Production, ProductionItem, Skirmish, ai_dispatch, ai_goals, economy, progression,
};

impl Skirmish {
    /// Current `ThingTemplate::calcCostToBuild`, including owned tech bonuses.
    #[must_use]
    pub fn build_cost(&self, owner: usize, product: usize) -> u32 {
        let cost = progression::integer_real(self.catalog[product].cost);
        progression::real_unsigned(cost * self.production_cost_multiplier(owner, product))
    }

    /// Pays once when a valid building foundation is placed.
    ///
    /// # Errors
    /// Rejects missing prerequisites, insufficient cash, obstructed placement, and unreachable sites.
    pub fn build(
        &mut self,
        worker: usize,
        type_index: usize,
        position: [f32; 2],
    ) -> Result<usize, &'static str> {
        let angle = self
            .catalog
            .get(type_index)
            .ok_or("Unknown building type")?
            .placement_angle;
        self.build_at_angle(worker, type_index, position, angle, false)
    }

    /// Places a building using the facing supplied by the original placement gesture.
    ///
    /// # Errors
    /// Rejects invalid builders, unavailable construction or an illegal rotated site.
    pub fn build_facing(
        &mut self,
        worker: usize,
        type_index: usize,
        position: [f32; 2],
        angle: f32,
    ) -> Result<usize, &'static str> {
        self.build_at_angle(worker, type_index, position, angle, false)
    }

    pub(in crate::skirmish) fn build_at_angle(
        &mut self,
        worker: usize,
        type_index: usize,
        position: [f32; 2],
        angle: f32,
        computer: bool,
    ) -> Result<usize, &'static str> {
        let actor = if computer {
            self.active_actor(worker)?
        } else {
            self.ready_actor(worker)?
        };
        let owner = actor.owner;
        if self.catalog[actor.type_index].kind != Kind::Builder {
            return Err("Select a builder first");
        }
        let unit = self
            .catalog
            .get(type_index)
            .ok_or("Unknown building type")?;
        if !unit.kind.is_building() || unit.faction != self.catalog[actor.type_index].faction {
            return Err("Builder cannot construct this type");
        }
        if !self.production_possible(worker, type_index) {
            return Err("Required construction command or prerequisite is unavailable");
        }
        if !angle.is_finite() || !position.iter().all(|value| value.is_finite()) {
            return Err("Building site is obstructed or outside the map");
        }
        let cost = self.build_cost(owner, type_index);
        self.clear_rubble_for_construction(type_index, position, angle);
        let world = [position[0], position[1], self.ground_height(position)];
        if !self.move_objects_for_construction(owner, type_index, world, angle) && !computer {
            return Err("Construction area contains objects that cannot move");
        }
        // buildObjectNow sends aiIdle before Dozer/Worker::construct validates.
        self.set_ai_order(worker, Order::Idle);
        self.clear_ai_goal(worker);
        self.entities[worker].ai.command.from_ai = true;
        if !computer {
            self.check_prerequisite(owner, type_index)?;
            if self.players[owner].cash < cost {
                return Err("Not enough money");
            }
            if !self.can_place_for_builder(type_index, position, angle, false, Some(worker)) {
                return Err("Building site is obstructed or outside the map");
            }
            if !self.build_site_reachable(worker, position) {
                return Err("Builder cannot reach this site");
            }
        }
        self.set_dozer_rebuilding(worker, false);
        let building = self.spawn(type_index, owner, position, false);
        self.entities[building].producer = Some(worker);
        self.entities[building].maintenance.builder = Some(worker);
        self.worker_leaving_supply(worker);
        self.players[owner].cash = self.players[owner].cash.saturating_sub(cost);
        self.set_object_orientation(building, angle);
        self.rebuild_navigation();
        self.entities[building].producer = Some(worker);
        self.entities[building].maintenance.builder = Some(worker);
        if self.entities[worker].ai.dozer.is_some() {
            self.new_dozer_task(worker, ai_dispatch::dozer::BUILD, building);
            return Ok(building);
        }
        self.set_order(worker, Order::Build(building));
        let dock = self.construction_approach(worker, building);
        self.entities[worker].ai.construction_dock = dock;
        Ok(building)
    }

    /// # Errors
    /// Rejects invalid builders, enemy structures or completed/dead construction sites.
    pub fn assist_build(&mut self, worker: usize, building: usize) -> Result<(), &'static str> {
        self.ready_actor(worker)?;
        self.resume_build(worker, building)
    }

    pub(in crate::skirmish) fn resume_build(
        &mut self,
        worker: usize,
        building: usize,
    ) -> Result<(), &'static str> {
        let actor = self.active_actor(worker)?;
        let target = self
            .entities
            .get(building)
            .ok_or("Building does not exist")?;
        if self.catalog[actor.type_index].kind != Kind::Builder
            || target.owner != actor.owner
            || !target.alive()
            || target.build_progress >= 1.0
            || !self.catalog[target.type_index].kind.is_building()
        {
            return Err("Choose an unfinished friendly building and a builder");
        }
        if self.entities[worker].ai.dozer.is_some() {
            return self.dozer_resume_command(worker, building);
        }
        self.set_order(worker, Order::Build(building));
        let dock = self.construction_approach(worker, building);
        self.entities[worker].ai.construction_dock = dock;
        Ok(())
    }

    /// # Errors
    /// Rejects incompatible production facilities, unavailable types, a full queue or insufficient cash.
    pub fn train(&mut self, producer: usize, type_index: usize) -> Result<(), &'static str> {
        self.ready_actor(producer)?;
        self.queue_unit(producer, type_index)
    }

    pub(in crate::skirmish) fn queue_unit(
        &mut self,
        producer: usize,
        type_index: usize,
    ) -> Result<(), &'static str> {
        let actor = self
            .entities
            .get(producer)
            .filter(|actor| actor.exists())
            .ok_or("Production object is missing")?;
        let owner = actor.owner;
        let unit = self.catalog.get(type_index).ok_or("Unknown unit type")?;
        if self.catalog[actor.type_index].production.is_none()
            || (self.catalog[actor.type_index]
                .behavior
                .production_exit
                .is_none()
                && self.catalog[actor.type_index].parking.is_none())
        {
            return Err("This building cannot produce that unit");
        }
        if !self.production_queue_available(producer) {
            return Err("Production queue is full");
        }
        self.check_production_prerequisite(producer, type_index)?;
        let cost = self.build_cost(owner, type_index);
        if self.players[owner].cash < cost {
            return Err("Not enough money");
        }
        let id = self.entities[producer].production_next_id(0);
        let next_id = id.checked_add(1).ok_or("Production IDs exhausted")?;
        let seconds = unit.build_seconds;
        let quantity = self.catalog[actor.type_index]
            .production
            .iter()
            .flatten()
            .find(|(name, _)| {
                self.catalog
                    .iter()
                    .find(|candidate| &candidate.name == name)
                    .is_some_and(|candidate| candidate.equivalent_to(unit))
            })
            .map_or(1, |(_, quantity)| *quantity);
        let parking_door = self.queue_parking_door(producer, type_index)?;
        self.players[owner].cash -= cost;
        self.entities[producer].next_production_id = next_id;
        self.entities[producer].queue.push_back(Production {
            quantity,
            produced: 0,
            parking_door,
            id,
            item: ProductionItem::Unit(type_index),
            remaining_seconds: seconds,
            total_seconds: seconds,
            elapsed_frames: 0.0,
        });
        self.entities[producer].production_added();
        Ok(())
    }

    /// # Errors
    /// Rejects noncollectors and unknown or empty depots.
    pub fn harvest(&mut self, id: usize, supply: usize) -> Result<(), &'static str> {
        let actor = self.ready_actor(id)?;
        if self.catalog[actor.type_index].supply.capacity == 0 {
            return Err("This unit cannot collect supplies");
        }
        if self
            .supplies
            .get(supply)
            .is_none_or(|depot| depot.boxes == 0)
        {
            return Err("Supply depot is empty or missing");
        }
        let object = self.supplies[supply].object;
        if !self.can_transfer_supplies(id, object) {
            return Err("Supply depot is unavailable");
        }
        self.ai_dock(
            id,
            economy::DockTarget::Warehouse(supply),
            ai_goals::COMMAND_FROM_PLAYER,
        );
        Ok(())
    }
}
