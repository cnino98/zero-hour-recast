//! Entity allocation and ordered native object initialization.
use crate::skirmish::{
    BodyKind, DrawableState, Entity, Kind, Skirmish, UnitType, VecDeque, ai_dispatch, battle_bus,
    battle_plan, behavior_instances, combat, combat_bike, containment, crew, emp, fire, firing,
    flight, force_event, hazards, helix, horde, income, locomotor, maintenance, minefield,
    module_updates, neutron_missile, nuclear_launcher, object_helpers, overlord, parking,
    production_exit, radar_update, railroad, salvage, special_power_completion, spy_vision,
    startup, stealth, weapons,
};

impl Skirmish {
    // ThingFactory::newObject chooses the template before allocation.
    pub(in crate::skirmish) fn resolve_variation(&mut self, index: usize) -> usize {
        let names = &self.catalog[index].variations;
        if names.is_empty() {
            return index;
        }
        let count = u32::try_from(names.len()).expect("validated variation count");
        let selected = usize::try_from(if count == 1 {
            0
        } else {
            startup::random_value(&mut self.random) % count
        })
        .expect("variation index fits usize");
        self.catalog
            .iter()
            .position(|unit| unit.name == names[selected])
            .expect("validated build variation template")
    }

    pub(in crate::skirmish) fn spawn(
        &mut self,
        type_index: usize,
        owner: usize,
        position: [f32; 2],
        complete: bool,
    ) -> usize {
        let id = self.new_object(type_index, owner, complete);
        let unit = &self.catalog[self.entities[id].type_index];
        let height = self.ground_height(position) + unit.preferred_height;
        let facing = unit.placement_angle;
        self.set_object_position(id, [position[0], position[1], height]);
        self.set_object_orientation(id, facing);
        self.observe_ground_partition(id);
        id
    }

    pub(in crate::skirmish) fn new_object_on_team(
        &mut self,
        type_index: usize,
        owner: usize,
        team: Option<usize>,
    ) -> usize {
        let id = self.allocate_object(type_index, owner, true);
        self.map_unit_produced(None, id);
        self.team_membership.set_team(id, team);
        self.register_object_updates(id);
        id
    }

    // ThingFactory::newObject: constructors and CREATE see Thing's identity
    // transform. The caller places the object only after the factory returns.
    pub(in crate::skirmish) fn new_object(
        &mut self,
        type_index: usize,
        owner: usize,
        complete: bool,
    ) -> usize {
        let id = self.allocate_object(type_index, owner, complete);
        self.map_unit_produced(None, id);
        self.register_object_updates(id);
        id
    }

    pub(in crate::skirmish) fn allocate_object(
        &mut self,
        type_index: usize,
        owner: usize,
        complete: bool,
    ) -> usize {
        let type_index = self.resolve_variation(type_index);
        let entity = self.create_entity(&self.catalog[type_index], type_index, owner, complete);
        let id = self.entities.len();
        self.entities.push(entity);
        if self.catalog[type_index]
            .kind_of
            .iter()
            .any(|kind| kind == "MINE")
        {
            let neutral = self.neutral_owner();
            self.players[neutral].academy.actions.mines =
                self.players[neutral].academy.actions.mines.wrapping_add(1);
        }
        self.renew_drawable_birth(id);
        self.update_objects.push(module_updates::Object::new(id));
        id
    }

    pub(in crate::skirmish) fn renew_drawable_birth(&mut self, id: usize) {
        self.entities[id].drawable.birth = self.next_drawable_birth;
        self.next_drawable_birth = self
            .next_drawable_birth
            .checked_add(1)
            .expect("drawable creation order exhausted");
    }

    pub(in crate::skirmish) fn spawn_native_projectile(
        &mut self,
        type_index: usize,
        owner: usize,
        position: [f32; 3],
        projectile_id: u64,
    ) -> usize {
        let id = self.allocate_object(type_index, owner, true);
        self.entities[id].native_projectile = Some(projectile_id);
        self.map_unit_produced(None, id);
        self.register_object_updates(id);
        self.set_object_position(id, position);
        id
    }

    pub(in crate::skirmish) fn spawn_native_hazard(
        &mut self,
        type_index: usize,
        owner: usize,
        position: [f32; 3],
        hazard_id: u64,
    ) -> usize {
        let id = self.allocate_object(type_index, owner, true);
        self.entities[id].native_hazard = Some(hazard_id);
        self.map_unit_produced(None, id);
        self.register_object_updates(id);
        self.set_object_position(id, position);
        id
    }

    fn create_entity(
        &self,
        unit: &UnitType,
        type_index: usize,
        owner: usize,
        complete: bool,
    ) -> Entity {
        let position = [0.0; 2];
        Entity {
            behaviors: behavior_instances::State::new(),
            mines: minefield::State::new(),
            selectable: unit.selectable,
            drawable: DrawableState::for_construction(complete, self.layout.model_environment),
            native_projectile: None,
            projectile_flight: None,
            native_hazard: None,
            physics_control: force_event::PhysicsControl::new(),
            ai: ai_dispatch::State::new(unit, self.tick, position, &self.ai_rules),
            update_owner: self.update_objects.len(),
            spy_vision: spy_vision::State::new(),
            radar: radar_update::State::new(),
            disabled_status: 0,
            disabled_observed: 0,
            crew: crew::State::new(),
            queue_exit: production_exit::QueueState::new(unit.behavior.production_exit.as_ref()),
            aircraft: None,
            parking: None,
            fire: None,
            stealth: stealth::State::for_unit(unit, self.tick),
            flammable: fire::flammable::ObjectState::new(),
            car_bomb: None,
            death_lifecycle: None,
            structure_death: None,
            spectre: None,
            nuclear_launcher: nuclear_launcher::State::default(),
            special_power_completions: vec![
                special_power_completion::State::default();
                unit.behavior.special_power_completions.len()
            ],
            emp: emp::State::default(),
            emp_until: 0,
            default_disabled_until: 0,
            neutron_missile: neutron_missile::State::default(),
            radius_decal: None,
            deployment: None,
            physical: None,
            helix: helix::State::new(),
            parachute: None,
            poison: hazards::PoisonState::new(),
            battle_plan: battle_plan::State::for_unit(unit),
            battle_bonuses: battle_plan::Bonuses::new(),
            salvage: salvage::State::new(unit.kind == Kind::Crate && unit.salvage.pickup.is_none()),
            attachment: overlord::State::new(),
            helpers: object_helpers::State::new(),
            object_status: 0,
            private_status: u8::from(matches!(unit.body_kind, BodyKind::Inactive)),
            horde: horde::State::new(),
            flight: None,
            chinook: None,
            containment: containment::State::new(),
            assault: None,
            delivery: None,
            hacking: income::State::new(),
            maintenance: maintenance::MaintenanceState::new(self.tick),
            type_index,
            owner,
            position,
            shroud_range_override: None,
            placed_height_offset: Some(-self.ground_height(position)),
            facing: 0.0,
            transform: None,
            layer: 1,
            trigger_position: [0; 2],
            // DozerAIUpdate::constructObject creates a foundation at exactly one HP.
            health: if complete { unit.initial_health } else { 1.0 },
            max_health: unit.max_health,
            experience: 0,
            experience_sink: None,
            veterancy: 0,
            veterancy_upgrades: 0,
            build_progress: if complete { 1.0 } else { 0.0 },
            cargo: 0,
            docking_flags: 0,
            dock: None,
            queue: VecDeque::new(),
            additional_production: Vec::new(),
            production_door_flags: 0,
            next_production_id: 1,
            rally_point: None,
            damage_state: combat::DamageState::for_unit(unit, complete),
            body_geometry: None,
            firing: firing::FiringTracker::new(),
            weapon_set: weapons::State::new(unit),
            hacked_until: 0,
            production_doors: parking::doors::State::new(),
            health_box_offset: [0.0; 3],
            battle_bus: unit.battle_bus.as_ref().map(|_| battle_bus::State::new()),
            combat_bike: combat_bike::State::new(),
            live_physics: None,
            railroad: unit
                .railroad
                .as_ref()
                .map(|rules| railroad::State::new(rules)),
            producer: None,
            construction_percent: if complete { 100.0 } else { 0.0 },
        }
    }
    pub(in crate::skirmish) fn initialize_created_object(&mut self, id: usize) {
        let actor = &self.entities[id];
        let unit = &self.catalog[actor.type_index];
        let height = self.object_position(id)[2];
        let flight = unit
            .locomotor
            .flight
            .as_ref()
            .map(|_| Box::new(flight::Motion::new(height)));
        self.entities[id].flight = flight;
        // Unregistered legacy AI remains outside the native dispatcher. The
        // registered AI constructor already selected NORMAL at its declaration.
        if self.entities[id].ai.registration.is_none() {
            self.initialize_locomotor_set(id);
        }
        if self.entities[id].aircraft.is_some() {
            self.choose_locomotor_set(id, locomotor::set::TAXI);
        }
        self.initialize_fire(id);
        self.initialize_death_lifecycle(id);
        self.set_mine_clearing(id, true);
        self.initialize_physical_object(id);
        self.initialize_battle_bonuses(id);
        if self.entities[id].battle_plan.is_some() {
            self.entities[id].ai.turret.enabled = false;
            self.entities[id].weapon_set.lock = weapons::Lock::Temporary;
        }
        self.initialize_crate(id);
        self.activate_upgrade_modules(id);
        self.initialize_progression_modules(id);
        // Object constructor excludes the frequently created projectile/inert objects.
        if !self.attack_kind(id, "PROJECTILE") && !self.attack_kind(id, "INERT") {
            self.notify_script_object_count_changed();
        }
        self.observe_ground_partition(id);
    }
}
