//! Admission, world construction, match reset and player initialization.
use super::{
    AiRules, AutoDepositUpgradeLookup, CELL_SIZE, EconomyRules, Faction, Grid, Kind, MapLayout,
    Player, PlayerSlot, PresentationEvents, ResolvedSlots, ScoreKeeper, Skirmish, UnitType,
    academy, ai, battle_plan, chinook, command_button_hunt, economy, group, map_scripts,
    module_updates, movement, occupancy, opponent, partition, path_service, radar_update, results,
    shell, special_power, startup, team_membership, tunnel, validate_catalog, validate_layout,
    visibility,
};

impl Skirmish {
    /// Creates the two-player playtest scenario on the supplied classified terrain.
    ///
    /// # Errors
    /// Rejects invalid source values, an incomplete faction catalog, or terrain without room for bases.
    pub fn new(
        terrain: crate::terrain::TerrainMap,
        catalog: Vec<UnitType>,
        player_faction: Faction,
        enemy_faction: Faction,
        rules: EconomyRules,
        ai_rules: AiRules,
        layout: MapLayout,
    ) -> Result<Self, &'static str> {
        validate_catalog(&catalog, &rules)?;
        ai::validate_rules(&catalog, &ai_rules)?;
        validate_layout(&layout)?;
        let grid = Grid::new(
            terrain.width(),
            terrain.height(),
            terrain.blocked_ground_cells(),
        )
        .map_err(|_| "Invalid movement terrain dimensions")?;
        let mut game = Self::create_world(terrain, catalog, rules, ai_rules, layout, grid)?;
        game.reset(player_faction, enemy_faction)?;
        Ok(game)
    }

    pub(super) fn create_world(
        terrain: crate::terrain::TerrainMap,
        catalog: Vec<UnitType>,
        rules: EconomyRules,
        ai_rules: AiRules,
        mut layout: MapLayout,
        grid: Grid,
    ) -> Result<Self, &'static str> {
        let player_count = layout.starts.len() + 1;
        let extent = [grid.width(), grid.height()].map(|cells| f32::from(cells) * CELL_SIZE);
        Ok(Self {
            mode: shell::Mode::Skirmish,
            rope_drawables: chinook::RopeDrawables::new(),
            presentation: PresentationEvents::new(),
            delivery_lists: Vec::new(),
            playable_extent: [[0.0; 2], extent],
            border_extent: layout.border_extent([[0.0; 2], extent]),
            spectre_selections: Vec::new(),
            spawn_selection_events: Vec::new(),
            deselected_objects: Vec::new(),
            slow_death_scale: 1.0,
            shared_power_queries: special_power::queries::Queries::default(),
            special_power_triggers: Vec::new(),
            completed_special_powers: Vec::new(),
            draw_icon_ui: true,
            update_scheduler: module_updates::Scheduler::new(),
            update_objects: Vec::new(),
            hulk_lifetime_override: None,
            projectile_indices: std::collections::BTreeMap::new(),
            hazard_indices: std::collections::BTreeMap::new(),
            team_membership: team_membership::Membership::new(),
            command_buttons: command_button_hunt::Definitions::empty(),
            command_set_products: std::collections::BTreeMap::new(),
            map_scripts: map_scripts::State::new(std::mem::take(&mut layout.scripts)),
            map_side_state: map_scripts::SideState::new(),
            bridge_objects: Vec::new(),
            radar_terrain_refresh_frame: 0,
            fire_history: std::collections::BTreeMap::new(),
            civilian_objects: std::collections::BTreeSet::new(),
            gravity: -1.0,
            construction_clears: Vec::new(),
            hazards: Vec::new(),
            projectile_streams: Vec::new(),
            hazard_serial: 0,
            tunnels: Vec::new(),
            caves: Vec::new(),
            disabled_sounds: std::array::from_fn(|_| String::new()),
            idle_workers: Vec::new(),
            map_objects: map_scripts::ObjectNames::new(),
            auto_deposit_upgrade: AutoDepositUpgradeLookup::Unresolved,
            radar_event_serial: 0,
            logic_update: false,
            map_loading: false,
            movement_terrain: terrain,
            catalog,
            entities: Vec::new(),
            players: Vec::new(),
            retaliation_enabled: Vec::new(),
            slots: Vec::new(),
            original_lobby_slots: Vec::new(),
            faction_choices: vec![Faction::Usa, Faction::China, Faction::Gla],
            player_colors: Vec::new(),
            start_positions: vec![None; player_count],
            supplies: Vec::new(),
            projectiles: Vec::new(),
            projectile_terrain: layout.take_terrain(extent)?,
            projectile_serial: 0,
            next_drawable_birth: 0,
            tick: 0,
            outcome: None,
            ended_at: None,
            end_game_at: None,
            defeated: vec![false; player_count],
            occupied: vec![false; player_count],
            navigation: grid.clone(),
            navigation_obstacles: movement::obstacles::Obstacles::new(),
            path_service: path_service::Service::new(),
            group_ids: group::Ids::new(),
            rubble_navigation: None,
            cliff_navigation: None,
            occupancy: occupancy::Occupancy::new(),
            visibility: visibility::Visibility::for_map(&layout, extent, player_count),
            partition: partition::Partition::new(layout.partition_cell_size, extent),
            grid,
            rules,
            superweapon_limit: 0,
            ai_rules,
            progression: None,
            repair_markers: Vec::new(),
            opponents: (0..player_count).map(|_| None).collect(),
            opponent_rules: None,
            attack_priorities: Vec::new(),
            trigger_state: opponent::map::TriggerState::new(),
            opponent_sequences: Vec::new(),
            random: startup::seed_random(layout.random_seed),
            layout,
        })
    }

    /// Skirmish setup options retained across match resets. Zero leaves superweapons unlimited.
    pub const fn set_match_options(&mut self, starting_cash: u32, superweapon_limit: u32) {
        self.rules.starting_cash = starting_cash;
        self.superweapon_limit = superweapon_limit;
    }

    /// Install the classified terrain corresponding to the routing grid.
    ///
    /// # Errors
    /// Rejects dimensions that differ from the map used to create this match.
    pub fn configure_movement_terrain(
        &mut self,
        terrain: crate::terrain::TerrainMap,
    ) -> Result<(), &'static str> {
        if terrain.width() != self.grid.width() || terrain.height() != self.grid.height() {
            return Err("Movement terrain dimensions do not match the routing grid");
        }
        let wall_pieces: Vec<_> = self.movement_terrain.wall_piece_ids().collect();
        self.movement_terrain = terrain;
        self.navigation.invalidate_navigation_terrain();
        for id in wall_pieces {
            self.movement_terrain.add_wall_piece(id);
        }
        self.allocate_map_wall_layer();
        self.bind_map_bridges();
        self.reclassify_navigation_obstacles();
        Ok(())
    }

    /// Restarts without reloading the catalog or changing the selected source values.
    ///
    /// # Errors
    /// Returns an error if either faction lacks starting types or no legal spawn space exists.
    pub fn reset(
        &mut self,
        player_faction: Faction,
        enemy_faction: Faction,
    ) -> Result<(), &'static str> {
        let slots = self.legacy_slots(player_faction, Some(enemy_faction));
        self.reset_slots(slots)
    }

    /// Starts the source single-player sandbox with no occupied opponent slot.
    /// # Errors
    /// Rejects missing starting types or terrain without space for the player.
    pub fn reset_sandbox(&mut self, faction: Faction) -> Result<(), &'static str> {
        let slots = self.legacy_slots(faction, None);
        self.reset_slots(slots)
    }

    pub(super) fn clear_match_state(&mut self) {
        self.draw_icon_ui = true;
        self.shared_power_queries = special_power::queries::Queries::default();
        self.special_power_triggers.clear();
        self.completed_special_powers.clear();
        self.fire_history.clear();
        self.presentation.deposit_events.clear();
        self.presentation.overcharge_events.clear();
        self.presentation.money_deposit_events.clear();
        for actor in &mut self.entities {
            actor.set_effectively_dead(true);
        }
        for object in (0..self.update_objects.len()).rev() {
            self.destroy_maintenance_object(self.update_objects[object].entity);
        }
        self.process_update_destruction_with_navigation(false);
        self.logic_update = false;
        self.update_scheduler.reset();
        self.update_objects.clear();
        self.projectile_indices.clear();
        self.hazard_indices.clear();
        self.team_membership = team_membership::Membership::new();
        self.entities.clear();
        self.rope_drawables = chinook::RopeDrawables::new();
        self.idle_workers.clear();
        self.presentation.dozer_feedback.clear();
        self.navigation_obstacles.clear();
        self.hazards.clear();
        self.projectile_streams.clear();
        self.presentation.burning_sound_events.clear();
        self.presentation.firestorm_events.clear();
        self.presentation.slave_welds.clear();
        self.hulk_lifetime_override = None;
        self.hazard_serial = 0;
        self.path_service = path_service::Service::new();
        self.group_ids = group::Ids::new();
        self.next_drawable_birth = 0;
        self.presentation.promotion_events.clear();
        self.presentation.car_bomb_events.clear();
        self.presentation.sabotage_events.clear();
        self.presentation.hijacker_events.clear();
        self.presentation.bone_fx.clear();
        self.presentation.body_particles.clear();
        self.presentation.object_fx_events.clear();
        self.presentation.structure_events.clear();
        self.presentation.object_sounds.clear();
        self.civilian_objects.clear();
        self.construction_clears.clear();
        self.presentation.terrain_movement_events.clear();
        self.presentation.battle_plan_events.clear();
        self.presentation.research_events.clear();
        self.presentation.advisor_events.clear();
        self.presentation.replacement_events.clear();
        self.presentation.bike_selection_events.clear();
        self.presentation.salvage_events.clear();
        self.presentation.money_crate_events.clear();
        self.presentation.container_sounds.clear();
        self.map_objects.clear();
        self.bridge_objects.clear();
        self.radar_terrain_refresh_frame = 0;
        self.caves.clear();
        self.map_scripts.reset(&mut self.random);
        self.opponent_sequences.clear();
        self.reset_map_navigation();
        self.presentation.hacking_events.clear();
        self.presentation.capture_events.clear();
        self.presentation.radar_events.clear();
        self.presentation.radar_attack_events.clear();
        self.radar_event_serial = 0;
        self.presentation.disable_events.clear();
        self.occupancy.clear();
        self.partition.clear();
        self.supplies.clear();
        self.presentation.shots.clear();
        self.presentation.laser_shots.clear();
        self.presentation.propaganda_events.clear();
        self.presentation.assistance_events.clear();
        self.presentation.weapon_fx.clear();
        self.presentation.sound_callbacks.clear();
        self.presentation.spectre_strafes.clear();
        self.presentation.particle_uplink_scorches.clear();
        self.presentation.emp_sparks.clear();
        self.presentation.neutron_scorches.clear();
        self.presentation.cash_bounties.clear();
        self.presentation.superweapon_eva.clear();
        self.presentation.attached_particles.clear();
        self.presentation.laser_initializations.clear();
        self.presentation.ability_feedback.clear();
        self.spectre_selections.clear();
        self.spawn_selection_events.clear();
        self.deselected_objects.clear();
        self.projectiles.clear();
        self.tick = 0;
        self.outcome = None;
        self.ended_at = None;
        self.end_game_at = None;
        self.defeated.fill(false);
    }

    fn reset_map_navigation(&mut self) {
        self.rubble_navigation = None;
        self.cliff_navigation = None;
        self.movement_terrain.reset_path_classification();
        self.movement_terrain.reset_water();
        self.movement_terrain.reset_bridges();
        self.grid.restore_ground_terrain(&self.movement_terrain);
    }

    pub(super) fn reset_players(
        &mut self,
        slots: Vec<PlayerSlot>,
        mut resolved: ResolvedSlots,
    ) -> Result<(), &'static str> {
        // Native map startup runs inside GameLogic::update, even though this
        // adapter constructs the initial scene outside an ordinary simulation step.
        self.map_loading = true;
        self.random = resolved.random;
        // Retire the previous match while its lobby owners and neutral boundary
        // still describe the live objects. A new lobby may have a different length.
        self.clear_match_state();
        let owner_span = self.layout.starts.len().max(
            slots
                .iter()
                .rposition(|slot| slot.occupied)
                .map_or(0, |last| last + 1),
        );
        self.original_lobby_slots = slots.clone();
        self.slots = slots;
        self.slots.resize_with(owner_span, || PlayerSlot {
            faction: None,
            occupied: false,
            difficulty: None,
            team: None,
            start: None,
            color: None,
        });
        resolved.factions.resize(owner_span, Faction::Civilian);
        resolved.colors.resize(owner_span, None);
        resolved.start_positions.truncate(owner_span);
        resolved.start_positions.resize(owner_span + 1, None);
        self.occupied = self
            .slots
            .iter()
            .map(|slot| slot.occupied)
            .chain([false])
            .collect();
        self.defeated = vec![false; self.occupied.len()];
        self.player_colors = resolved.colors;
        self.start_positions = resolved.start_positions;
        let result = self.create_map_players(resolved.factions);
        self.map_loading = false;
        result
    }

    pub(super) fn create_map_players(
        &mut self,
        factions: Vec<Faction>,
    ) -> Result<(), &'static str> {
        self.rebuild_navigation();
        self.players = factions
            .into_iter()
            .map(|faction| new_player(faction, self.rules.starting_cash))
            .collect();
        self.players.push(new_player(Faction::Civilian, 0));
        self.initialize_map_side_players()?;
        self.reset_player_identities()?;
        self.occupied.resize(self.players.len(), false);
        self.defeated.resize(self.players.len(), false);
        self.retaliation_enabled = vec![false; self.players.len()];
        self.tunnels = (0..self.players.len())
            .map(|_| tunnel::Network::new())
            .collect();
        self.visibility.reset(self.players.len());
        self.reset_progression();
        self.spawn_map_bridges()?;
        self.spawn_neutral_objects()?;
        for owner in 0..self.slots.len() {
            if !self.occupied[owner] {
                continue;
            }
            let center = self
                .type_for(owner, Kind::CommandCenter)
                .ok_or("Faction has no command center")?;
            let builder = self
                .type_for(owner, Kind::Builder)
                .ok_or("Faction has no builder")?;
            // GameLogic::placeNetworkBuildingsForPlayer places the command center
            // at Player_N_Start; it does not relocate it to a generated base site.
            let start = self.start_positions[owner].ok_or("Occupied player has no map start")?;
            let position = self.layout.starts[start].position;
            if self.cell_at(position).is_none() {
                return Err("Player start is outside the map");
            }
            let command_center = self.spawn(center, owner, position, true);
            self.native_build_complete(command_center);
            // GameLogic notifies the player after placeObjectAtPosition's build callbacks.
            self.notify_script_object_count_changed();
            self.record_built(command_center);
            self.players[owner].statistics.money_spent += self.catalog[center].cost;
            self.update_ground_contacts();
            self.rebuild_navigation();
            let geometry = &self.catalog[center];
            let sphere_radius = if matches!(
                geometry.geometry.shape,
                crate::collision_geometry::Shape::Box
            ) {
                let major_squared = geometry.geometry.major.powi(2);
                let minor_squared = geometry.geometry.minor.powi(2);
                let height_squared = (geometry.geometry.height * 0.5).powi(2);
                (major_squared + minor_squared + height_squared).sqrt()
            } else {
                geometry.geometry.major.max(geometry.geometry.height * 0.5)
            };
            let wanted = self.layout.starts[start]
                .rally
                .unwrap_or([position[0], position[1] - sphere_radius * 0.5]);
            let mut random = self.random;
            let exit = self.starting_builder_position(builder, wanted, sphere_radius, &mut random);
            self.random = random;
            let exit = exit.ok_or("No builder spawn space")?;
            let builder = self.spawn(builder, owner, exit, true);
            self.native_build_complete(builder);
            // GameLogic::placeNetworkBuildingsForPlayer calls Player::onUnitCreated.
            self.notify_script_object_count_changed();
            self.record_built(builder);
        }
        self.update_ground_contacts();
        self.reset_opponent();
        self.update_power();
        self.update_visibility();
        Ok(())
    }

    #[must_use]
    pub fn type_for(&self, owner: usize, kind: Kind) -> Option<usize> {
        let faction = self.players.get(owner)?.faction;
        self.catalog
            .iter()
            .position(|unit| unit.faction == faction && unit.kind == kind)
    }
}

pub(super) const fn new_player(faction: Faction, cash: u32) -> Player {
    Player {
        selected_objects: Vec::new(),
        preordered: false,
        units_should_hunt: false,
        supply_centers: Vec::new(),
        supply_warehouses: Vec::new(),
        production_cost_changes: Vec::new(),
        battle_plans: battle_plan::Army::new(),
        upgrades: Vec::new(),
        upgrades_in_progress: Vec::new(),
        faction,
        side: None,
        playable_side: false,
        color: None,
        statistics: ScoreKeeper::new(),
        cash,
        power: 0,
        rank: 1,
        skill_points: 0,
        science_points: 0,
        sciences: Vec::new(),
        acquired_sciences: Vec::new(),
        completed_upgrades: Vec::new(),
        cash_bounty: 0.0,
        power_ready_at: Vec::new(),
        special_power_ready: std::collections::BTreeMap::new(),
        academy: results::AcademyStats {
            actions: academy::Actions::new(),
            production: academy::production::Production::new(),
            timing: academy::timing::Timing::new(),
            special_powers_used: 0,
            units_entered_tunnel: 0,
            mines_cleared: 0,
            researched_radar: false,
            buildings_captured: 0,
        },
        energy: economy::Energy::new(),
        native_money: economy::MoneyState::new(),
        radar: radar_update::PlayerRadar::new(),
    }
}
