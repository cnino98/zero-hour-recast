use generals_assets::HeightMap;
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND;
#[cfg(all(test, local_validation))]
mod all_ai_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/all_ai_tests.rs"
    ));
}
#[cfg(test)]
mod camera_controls_tests;
#[cfg(all(test, local_validation))]
pub mod map_fixture {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/map_fixture.rs"
    ));
}
pub mod camera_controls;
mod camera_motion;
pub use camera_motion::State as CameraMotion;
mod camera_terrain;
mod maps;
#[cfg(all(test, local_validation))]
mod observer_ui_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/observer_ui_tests.rs"
    ));
}
#[cfg(all(test, local_validation))]
mod pad_descent_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/pad_descent_tests.rs"
    ));
}
pub mod saved_match;
mod saved_view;
pub mod shell_map;
pub mod startup;
#[cfg(local_validation)]
pub use maps::verify as verify_maps;
#[cfg(test)]
pub mod schedule_tests;
#[cfg(all(test, local_validation))]
mod world_route_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/world_route_tests.rs"
    ));
}

use crate::{
    control_bar, input, playtest_ui, playtest_view, selection_feedback, skirmish_data,
    terrain::Terrain,
    waypoint_display,
    world_data::{self, CameraSettings},
};
use bevy::{prelude::*, window::PrimaryWindow};
use generals_assets::{map::MapData, virtual_assets::VirtualAssets};
#[cfg(local_validation)]
use generals_sim::skirmish::Kind;
use generals_sim::skirmish::{Faction, OpponentDifficulty, PlayerSlot, Skirmish};
use std::{error::Error, path::Path, time::Instant};

#[derive(Resource)]
pub struct Match {
    pub observer_player: Option<usize>,
    pub observer_look_at_player: Option<usize>,
    pub observer_players: Vec<usize>,
    pub simulation: Skirmish,
    pub commands: input::commands::Queue,
    pub selected: Vec<usize>,
    /// Player current-selection Squad, separate from unique selected drawables.
    pub logic_selection: Vec<usize>,
    pub placing: Option<input::placement::Placement>,
    pub started: bool,
    pub paused: bool,
    pub promotions_open: bool,
    pub generation: u32,
    pub opponent_difficulty: Option<OpponentDifficulty>,
    pub opponent_faction: Faction,
    pub game_speed: u8,
}

impl Match {
    fn new(simulation: Skirmish, start_match: bool) -> Self {
        let mut battle = Self {
            observer_player: None,
            observer_look_at_player: None,
            observer_players: Vec::new(),
            simulation,
            commands: input::commands::Queue::default(),
            selected: Vec::new(),
            logic_selection: Vec::new(),
            placing: None,
            started: false,
            paused: false,
            promotions_open: false,
            generation: 0,
            opponent_difficulty: Some(OpponentDifficulty::Easy),
            opponent_faction: Faction::China,
            game_speed: 30,
        };
        if start_match {
            battle.start(Faction::Usa);
        }
        battle
    }

    pub fn start(&mut self, faction: Faction) {
        let opponent = match faction {
            Faction::Usa | Faction::UsaAirForce | Faction::UsaLaser | Faction::UsaSuperweapon => {
                Faction::China
            }
            Faction::China | Faction::ChinaTank | Faction::ChinaInfantry | Faction::ChinaNuke => {
                Faction::Gla
            }
            Faction::Gla | Faction::GlaToxin | Faction::GlaDemolition | Faction::GlaStealth => {
                Faction::Usa
            }
            Faction::Civilian => unreachable!("Neutral is not a local player faction"),
        };
        self.start_configured(faction, opponent, Some(OpponentDifficulty::Easy));
    }

    pub fn start_configured(
        &mut self,
        faction: Faction,
        opponent_faction: Faction,
        difficulty: Option<OpponentDifficulty>,
    ) {
        if let Err(error) = crate::persistence::finish_for_transition(self) {
            self.commands.replay_error = Some(error);
            return;
        }
        let reset = match difficulty {
            Some(difficulty) => {
                self.simulation
                    .reset_with_difficulty(faction, opponent_faction, difficulty)
            }
            None => self.simulation.reset_sandbox(faction),
        };
        match reset {
            Ok(()) => self.begin(),
            Err(error) => eprintln!("Unable to start match: {error}"),
        }
    }

    pub fn start_slots(&mut self, slots: Vec<PlayerSlot>) {
        if let Err(error) = crate::persistence::finish_for_transition(self) {
            self.commands.replay_error = Some(error);
            return;
        }
        match self.simulation.reset_slots(slots) {
            Ok(()) => self.begin(),
            Err(error) => eprintln!("Unable to start match: {error}"),
        }
    }

    fn begin(&mut self) {
        self.commands.clear();
        self.observer_player = None;
        self.observer_look_at_player = None;
        self.observer_players.clear();
        self.opponent_faction = self.simulation.players[1].faction;
        self.opponent_difficulty = self.simulation.slots[1]
            .difficulty
            .filter(|_| self.simulation.slots[1].occupied);
        self.selected.clear();
        self.logic_selection.clear();
        for owner in 0..self.simulation.players.len() {
            if self.simulation.player_active(owner)
                && let Some(center) = self.simulation.initialize_command_center_selection(owner)
                && owner == 0
                && !self.observing_from_start()
            {
                self.selected.push(center);
                self.logic_selection.push(center);
            }
        }
        self.placing = None;
        self.started = true;
        self.paused = false;
        self.promotions_open = false;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn restart(&mut self) {
        self.start_slots(self.simulation.original_lobby_slots().to_vec());
    }

    /// `CommandXlat` audio retains GUI drawables while logic uses its current Squad.
    pub(crate) fn command_drawables(&self) -> &[usize] {
        if self.commands.executing {
            &self.commands.drawables
        } else {
            &self.selected
        }
    }

    /// The requested all-AI setup keeps every map slot available to the AI.
    pub fn observing_from_start(&self) -> bool {
        self.simulation
            .slots
            .first()
            .is_some_and(|slot| slot.difficulty.is_some())
    }

    /// Interactive gameplay excludes the live, scripted world behind shell menus.
    pub const fn in_game(&self) -> bool {
        self.started && !self.simulation.is_shell()
    }

    pub fn local_player_active(&self) -> bool {
        !self.commands.journal.replaying()
            && !self.observing_from_start()
            && self.simulation.player_active(0)
    }

    /// Native `ReplayObserver` view, separate from each occupied player's shroud.
    pub fn viewed_player(&self) -> usize {
        self.observer_player.unwrap_or_else(|| self.local_player())
    }

    /// Army whose objects are locally viewed by the tactical renderer.
    pub fn observed_army(&self) -> Option<usize> {
        if self.simulation.is_shell() {
            Some(self.simulation.shell_local_player())
        } else if self.local_player_active() {
            Some(0)
        } else {
            self.observer_player
        }
    }

    /// The actual local player retains its identity while following an army.
    pub fn local_player(&self) -> usize {
        if self.simulation.is_shell() {
            self.simulation.shell_local_player()
        } else if self.observing_from_start() || self.commands.journal.replaying() {
            self.simulation.observer_viewer()
        } else {
            0
        }
    }

    pub fn resource_owner(&self) -> Option<usize> {
        if self.local_player_active() {
            Some(0)
        } else {
            // ControlBar::getCurrentlyViewedPlayer uses the selected information
            // player even when GameData disables render follow.
            self.observer_look_at_player
        }
    }
}

#[derive(Resource)]
pub struct CameraRig {
    pub focus: Vec2,
    pub distance: f32,
    pub generation: u32,
    pub settings: CameraSettings,
    pub motion: CameraMotion,
}

#[cfg(all(test, local_validation))]
pub use shell_map::{
    installed_match as installed_shell_match, installed_world as installed_shell_world,
};

struct LoadConfiguration<'a> {
    shell: bool,
    opponent: bool,
    start_match: bool,
    factions: &'a [Faction],
    #[cfg(local_validation)]
    capture: &'a ScreenCapture,
}

impl<'a> LoadConfiguration<'a> {
    const fn normal(factions: &'a [Faction]) -> Self {
        Self {
            shell: false,
            opponent: true,
            start_match: false,
            factions,
            #[cfg(local_validation)]
            capture: &ScreenCapture::None,
        }
    }

    fn catalog(
        &self,
        assets: &VirtualAssets,
        objects: &[generals_assets::map::MapObject],
        scripts: &generals_assets::scripts::MapScripts,
    ) -> Result<skirmish_data::SkirmishData, Box<dyn Error>> {
        if self.shell {
            let templates = crate::shell_scripts::templates(scripts)?;
            skirmish_data::load_for_shell(assets, objects, scripts, &templates)
        } else {
            skirmish_data::load_for_factions(assets, objects, self.factions)
        }
    }

    fn prepare_battle(
        &self,
        world: &mut World,
        assets: &VirtualAssets,
        simulation: Skirmish,
        audio: &mut crate::source_audio::SourceAudio,
    ) -> Result<Match, Box<dyn Error>> {
        audio.load_map_ambient(assets, &simulation)?;
        load_feedback(world, assets, &simulation)?;
        let mut battle = Match::new(simulation, self.start_match);
        if self.shell {
            battle.started = true;
        }
        Ok(battle)
    }
}

fn load_map_configured(
    world: &mut World,
    root: &Path,
    config: &LoadConfiguration<'_>,
    map_name: &str,
    allow_preview: bool,
) -> Result<CameraSettings, Box<dyn Error>> {
    let report = startup::phase_reporter(world, map_name);
    let (assets, map, mut metadata, weather) = load_map_inputs(world, root, map_name)?;
    report("inputs")?;
    let objects = &map.objects;
    let triggers = &map.triggers;
    let time_of_day = map.lighting.as_ref().map(|lighting| lighting.time_of_day);
    let mut data = config.catalog(&assets, objects, &metadata)?;
    report("catalog")?;
    let (mut settings, preferences, values) =
        map_settings(world, &assets, root, &mut data.visibility)?;
    settings.observer_position = shell_map::initial_position(objects).truncate().to_array();

    let (opponent, script_map) = load_opponent_map(&assets, &map, &mut metadata, config)?;
    let ground = (map.heightmap, map.tiles);
    let (terrain, navigation, regular_bridges) =
        load_navigation(&assets, ground, &settings, triggers, objects)?;
    report("navigation")?;
    let (layout, world_objects) = load_map_world(
        &assets,
        (&metadata, time_of_day),
        objects,
        &terrain,
        &mut data,
        regular_bridges,
        (&script_map, allow_preview, config.shell),
    )?;
    report("world")?;
    let ui = load_controls(
        world,
        &assets,
        root,
        &data.types,
        (map_name, &map.world_properties),
        &terrain,
        &layout,
    )?;
    let move_hints = crate::move_hint::load(&assets, map.lighting.as_ref())?;
    let mouse = load_mouse(&assets, root, &data.types, &values)?;
    report("controls")?;
    let (mut animations, projectiles) = load_unit_art(&assets, &mut data, &world_objects)?;
    let detail = world.resource::<crate::graphics_settings::GameLod>();
    let mut tracks = crate::model_animation::load_tracks(&assets, detail, &animations)?;
    report("animations")?;
    let (mut audio, mut particles, tree_shadows) = load_environment_effects(
        &assets,
        &data.types,
        root,
        &layout.scripts,
        &values,
        &world_objects,
        &animations,
    )?;

    report("audio_particles")?;
    let effects = load_unit_effects(&assets, &mut data)?;
    let art = MapArtInputs {
        catalog: &data,
        logical: animations.logical_only_models(),
        layout: &layout,
    };
    let mut scene = load_world_models(
        &assets,
        &art,
        &settings,
        &terrain,
        map.lighting.as_ref(),
        objects,
        triggers,
    )?;
    report("models")?;
    scene.prepare_ground_effects(objects, &mut particles.scorches, &mut tracks)?;
    animations.retain_models(std::mem::take(&mut data.models), layout.random_seed);
    #[cfg(local_validation)]
    config
        .capture
        .load_world_scene(world, objects, triggers, &terrain, &navigation)?;
    let mut simulation =
        prepare_simulation(world, data, navigation, layout, opponent, config.shell)?;
    terrain.configure_projectiles(&mut simulation, projectiles.partition_cell_size)?;
    scene.models.add_player_colors(&simulation)?;
    let battle = config.prepare_battle(world, &assets, simulation, &mut audio)?;
    scene
        .radar
        .configure_bridges(&assets, &terrain, &battle.simulation, battle.generation)?;
    let loaded = saved_match::Loaded::new(root, map_name, config.factions, &assets)?;
    if let Some(preferences) = preferences {
        world.insert_resource(preferences);
    }
    world.insert_resource(battle);
    world.insert_resource(projectiles);
    particles.install(world);
    effects.insert(world);
    scene.install(world, terrain, world_objects, tree_shadows, weather);
    world.insert_resource(audio);
    world.insert_resource(animations);
    world.insert_resource(tracks);
    world.insert_resource(ui);
    world.insert_resource(mouse);
    world.insert_resource(move_hints);
    world.insert_resource(loaded);
    report("complete")?;
    Ok(settings)
}

fn load_opponent_map(
    assets: &VirtualAssets,
    map: &MapData,
    metadata: &mut generals_assets::scripts::MapScripts,
    configuration: &LoadConfiguration<'_>,
) -> Result<
    (
        Option<generals_sim::skirmish::OpponentRules>,
        generals_sim::skirmish::OpponentMap,
    ),
    Box<dyn Error>,
> {
    let opponent = configuration
        .opponent
        .then(|| {
            crate::opponent_data::load_for_factions(assets, map, configuration.factions, metadata)
        })
        .transpose()?;
    let script_map = crate::opponent_data::map_data(map)?;
    Ok((opponent, script_map))
}

fn load_mouse(
    assets: &VirtualAssets,
    root: &Path,
    catalog: &[generals_sim::skirmish::UnitType],
    values: &crate::options_preferences::Values,
) -> Result<input::Mouse, Box<dyn Error>> {
    let mut mouse = input::load(assets, &root.join("UserData/Options.ini"), catalog)?;
    mouse.set_alternate_mouse(values.alternate_mouse);
    mouse.set_double_click_attack_move(values.double_click_attack_move);
    Ok(mouse)
}

fn prepare_simulation(
    world: &World,
    data: skirmish_data::SkirmishData,
    movement_terrain: generals_sim::terrain::TerrainMap,
    layout: generals_sim::skirmish::MapLayout,
    opponent: Option<generals_sim::skirmish::OpponentRules>,
    shell: bool,
) -> Result<Skirmish, Box<dyn Error>> {
    let deposit_cache = world.get_resource::<Match>().map_or(
        generals_sim::skirmish::AutoDepositUpgradeLookup::Unresolved,
        |battle| battle.simulation.auto_deposit_upgrade_cache(),
    );
    let mut simulation = if shell {
        data.into_shell(movement_terrain, layout)?
    } else {
        data.into_simulation(movement_terrain, layout)?
    };
    simulation.restore_auto_deposit_upgrade_cache(deposit_cache);
    if let Some(opponent) = opponent {
        simulation.configure_opponent(opponent, 1, OpponentDifficulty::Easy)?;
    }
    Ok(simulation)
}

fn load_map_overrides(
    assets: VirtualAssets,
    map_name: &str,
    previous_weather: Option<&crate::weather_view::WeatherView>,
) -> Result<(VirtualAssets, crate::weather_view::WeatherView), Box<dyn Error>> {
    let baseline = crate::weather_view::data::load(&assets)?;
    let map_ini = world_data::map_content(&assets, map_name)?;
    let overrides_weather = map_ini
        .effective_files
        .iter()
        .any(|asset| asset.path.eq_ignore_ascii_case("data/ini/weather.ini"));
    let assets = assets.with_map_ini_provenance(map_ini.effective_files, map_ini.raw_sources)?;
    let weather = crate::weather_view::WeatherView::load(
        &assets,
        baseline,
        overrides_weather,
        previous_weather,
    )?;
    Ok((assets, weather))
}

fn load_navigation(
    assets: &VirtualAssets,
    (heightmap, tiles): (HeightMap, generals_assets::map::TerrainTiles),
    settings: &CameraSettings,
    triggers: &[generals_assets::map::PolygonTrigger],
    records: &[generals_assets::map::MapObject],
) -> Result<
    (
        Terrain,
        generals_sim::terrain::TerrainMap,
        Vec<generals_sim::skirmish::RegularBridge>,
    ),
    Box<dyn Error>,
> {
    let terrain = Terrain::new(
        heightmap,
        tiles,
        settings.adjust_cliffs,
        settings.three_way_blends,
    )?;
    let mut movement = terrain.classify_movement(triggers, records)?;
    terrain.configure_build_restrictions(assets, &mut movement)?;
    let bridges = world_data::install_bridges(assets, records, &terrain, &mut movement)?;
    Ok((terrain, movement, bridges))
}

fn load_map_world(
    assets: &VirtualAssets,
    (metadata, map_time): (&generals_assets::scripts::MapScripts, Option<u32>),
    records: &[generals_assets::map::MapObject],
    terrain: &Terrain,
    data: &mut skirmish_data::SkirmishData,
    regular_bridges: Vec<generals_sim::skirmish::RegularBridge>,
    (script_map, allow_preview, shell): (&generals_sim::skirmish::OpponentMap, bool, bool),
) -> Result<
    (
        generals_sim::skirmish::MapLayout,
        playtest_view::WorldObjects,
    ),
    Box<dyn Error>,
> {
    crate::skirmish_data::railroad::validate_map(script_map, records, &data.types, terrain)?;
    let load = if shell {
        world_data::load_shell
    } else {
        world_data::load
    };
    let (mut layout, objects) = load(
        assets,
        records,
        terrain,
        &data.types,
        &mut data.models,
        map_time,
    )?;
    layout.regular_bridges = regular_bridges;
    if shell {
        crate::shell_scripts::load_startup(metadata, &data.types, assets)?.apply(&mut layout);
        layout.scripts = crate::shell_scripts::load(
            metadata,
            records,
            &data.types,
            script_map,
            terrain,
            assets,
        )?;
        return Ok((layout, objects));
    }
    crate::map_scripts::load_startup(metadata, &data.types, assets)?.apply(&mut layout);
    layout.scripts = load_scripts(
        assets,
        metadata,
        records,
        &layout,
        &data.types,
        script_map,
        allow_preview,
    )?;
    Ok((layout, objects))
}

fn load_unit_art(
    assets: &VirtualAssets,
    data: &mut skirmish_data::SkirmishData,
    objects: &playtest_view::WorldObjects,
) -> Result<
    (
        crate::model_animation::Animations,
        crate::projectile_render::Projectiles,
    ),
    Box<dyn Error>,
> {
    let mut animations = crate::model_animation::load(assets, &mut data.models, &data.types)?;
    animations.load_world(assets, &mut data.models, objects)?;
    animations.bind_logical_bones(&mut data.types);
    let projectiles =
        crate::projectile_data::load(assets, &mut data.types, &data.models, &animations)?;
    Ok((animations, projectiles))
}

fn load_environment_effects(
    assets: &VirtualAssets,
    catalog: &[generals_sim::skirmish::UnitType],
    root: &Path,
    scripts: &[generals_sim::skirmish::map_scripts::Script],
    values: &crate::options_preferences::Values,
    world_objects: &playtest_view::WorldObjects,
    animations: &crate::model_animation::Animations,
) -> Result<
    (
        crate::source_audio::SourceAudio,
        crate::particles::Particles,
        crate::tree_buffer::shadows::Shadows,
    ),
    Box<dyn Error>,
> {
    let tree_shadows = crate::tree_buffer::shadows::load(
        assets,
        world_objects
            .0
            .iter()
            .any(|object| object.tree_data.is_some())
            || !animations.tree_draws.is_empty(),
    )?;
    let effects = crate::tree_buffer::effect_names(world_objects, animations);
    let mut audio = load_map_audio(assets, catalog, root, scripts, values)?;
    audio.load_position_sounds(assets, &effects)?;
    let particles = crate::particles::load_with_position_effects(assets, catalog, &effects)?;

    Ok((audio, particles, tree_shadows))
}

fn load_map_audio(
    assets: &VirtualAssets,
    catalog: &[generals_sim::skirmish::UnitType],
    root: &Path,
    scripts: &[generals_sim::skirmish::map_scripts::Script],
    values: &crate::options_preferences::Values,
) -> Result<crate::source_audio::SourceAudio, Box<dyn Error>> {
    // Projectile modules supply the Bunker Buster object-FX audio dependencies.
    let mut audio = crate::source_audio::load(assets, catalog, &root.join("UserData/Options.ini"))?;
    audio.load_map_sounds(assets, scripts)?;
    audio.apply_volumes(values.music, values.sound, values.sound3d, values.voice);
    audio.apply_money_transaction_volume(values.money_transaction_volume);
    Ok(audio)
}

struct UnitEffects {
    particle_uplink: crate::particle_uplink::Presentation,
    emitters: crate::w3d_emitter::Definitions,
    lasers: crate::laser_beam::Lasers,
    streams: crate::projectile_stream::Streams,
    garrison_guns: crate::model_animation::garrison::Guns,
    orientation: crate::particles::orientation::Orientation,
    debris: crate::physical_debris::Models,
}

impl UnitEffects {
    fn insert(self, world: &mut World) {
        crate::w3d_emitter::replace_scene(world, self.emitters);
        world.insert_resource(self.debris);
        world.insert_resource(self.particle_uplink);
        world.insert_resource(self.lasers);
        world.init_resource::<crate::structure_view::Structures>();
        world.init_resource::<crate::sway::Sway>();
        world.insert_resource(self.streams);
        world.insert_resource(self.orientation);
        world.insert_resource(self.garrison_guns);
    }
}

fn load_unit_effects(
    assets: &VirtualAssets,
    data: &mut skirmish_data::SkirmishData,
) -> Result<UnitEffects, Box<dyn Error>> {
    let emitters = crate::w3d_emitter::load(assets, &data.types, &data.models)?;
    let lasers = crate::laser_beam::load(assets, &data.types)?;
    let streams = crate::projectile_stream::load(assets, &data.types)?;
    let garrison_guns = crate::model_animation::garrison::load(assets, &mut data.models)?;
    let orientation = crate::particles::orientation::load(assets, &mut data.models)?;
    let debris = crate::physical_debris::load(assets, &data.types, &mut data.models)?;
    let particle_uplink = crate::particle_uplink::load(assets, &data.types)?;
    Ok(UnitEffects {
        particle_uplink,
        emitters,
        lasers,
        streams,
        garrison_guns,
        orientation,
        debris,
    })
}

struct MapArtInputs<'a> {
    catalog: &'a skirmish_data::SkirmishData,
    logical: std::collections::BTreeSet<usize>,
    layout: &'a generals_sim::skirmish::MapLayout,
}

struct MapScene {
    models: playtest_view::Models,
    water: crate::water_view::WaterView,
    fog: crate::visibility_view::Fog,
    radar: crate::radar::Radar,
    casters: crate::model_shadows::Casters,
    occlusion: crate::occlusion::Settings,
}

impl MapScene {
    fn prepare_ground_effects(
        &self,
        objects: &[generals_assets::map::MapObject],
        scorches: &mut crate::scorch::Scorches,
        tracks: &mut crate::model_animation::TerrainTracks,
    ) -> Result<(), Box<dyn Error>> {
        scorches.set_color(self.models.scorch_color());
        scorches.load_placed(objects)?;
        tracks.set_color(self.models.track_color());
        Ok(())
    }

    fn install(
        self,
        world: &mut World,
        terrain: Terrain,
        objects: playtest_view::WorldObjects,
        shadows: crate::tree_buffer::shadows::Shadows,
        weather: crate::weather_view::WeatherView,
    ) {
        world.insert_resource(terrain);
        world.insert_resource(objects);
        world.insert_resource(shadows);
        world.insert_resource(weather);
        world.insert_resource(self.models);
        world.insert_resource(self.water);
        // Retire the previous map's drawable clear frames before a replay can record this scene.
        world.insert_resource(crate::model_animation::draw_visibility::DrawVisibility::new());
        world.insert_resource(self.fog);
        world.insert_resource(self.radar);
        world.insert_resource(self.casters);
        world.insert_resource(self.occlusion);
    }
}

fn load_world_models(
    assets: &VirtualAssets,
    art: &MapArtInputs,
    settings: &CameraSettings,
    terrain: &Terrain,
    lighting: Option<&generals_assets::map::MapLighting>,
    objects: &[generals_assets::map::MapObject],
    triggers: &[generals_assets::map::PolygonTrigger],
) -> Result<MapScene, Box<dyn Error>> {
    let source = (art.catalog.models.as_slice(), &art.logical);
    let fog = crate::visibility_view::Fog::load(assets)?;
    let radar = crate::radar::Radar::load(assets, terrain, triggers)?;
    let mut models =
        playtest_view::Models::load(assets, source, &settings.time_of_day, terrain, lighting)
            .map_err(|error| format!("Original world models: {error}"))?;
    models.load_roads(assets, objects, terrain)?;
    let water = crate::water_view::WaterView::load(
        assets,
        triggers,
        terrain,
        models.water_lighting(),
        &settings.time_of_day,
    )?;
    let occlusion = crate::occlusion::load(assets)?;
    let casters = crate::model_shadows::load(
        assets,
        &art.catalog.types,
        &art.layout.world_objects,
        models.shadow_light_position(),
        lighting.and_then(|light| light.shadow_color),
    )?;
    Ok(MapScene {
        models,
        water,
        fog,
        radar,
        casters,
        occlusion,
    })
}

fn load_controls(
    world: &World,
    assets: &VirtualAssets,
    root: &Path,
    catalog: &[generals_sim::skirmish::UnitType],
    map: (
        &str,
        &std::collections::BTreeMap<String, generals_assets::map::MapValue>,
    ),
    terrain: &Terrain,
    layout: &generals_sim::skirmish::MapLayout,
) -> Result<control_bar::UiData, Box<dyn Error>> {
    let mut ui = control_bar::load_for_map(
        assets,
        catalog,
        &root.join("UserData/Options.ini"),
        Some(map.0),
    )
    .map_err(|error| format!("Original control bar: {error}"))?;
    configure_preview(&mut ui, assets, map.0, map.1, terrain, layout);
    if let Some(maps) = world.get_resource::<crate::map_selection::MapSelection>() {
        maps.load_previews(assets, &mut ui);
    }
    Ok(ui)
}

fn map_settings(
    world: &mut World,
    assets: &VirtualAssets,
    root: &Path,
    visibility: &mut generals_sim::skirmish::visibility::VisibilityRules,
) -> Result<
    (
        CameraSettings,
        Option<crate::options_preferences::Preferences>,
        crate::options_preferences::Values,
    ),
    Box<dyn Error>,
> {
    let mut settings = world_data::camera_settings(assets, root)?;
    let preferences = if world.contains_resource::<crate::options_preferences::Preferences>() {
        None
    } else {
        Some(crate::options_preferences::Preferences::load(
            assets,
            &root.join("UserData/Options.ini"),
        )?)
    };
    let selected = preferences
        .as_ref()
        .unwrap_or_else(|| world.resource::<crate::options_preferences::Preferences>());
    // GlobalData::parseGameDataDefinition applies OptionPreferences after INI overrides.
    visibility.enable_player_observer = selected.player_observer_enabled();
    let values = selected.applied().clone();
    let presets = crate::graphics_settings::Presets::load(assets)?;
    let detail = presets.current(
        selected,
        world.get_resource::<crate::graphics_settings::GameLod>(),
    );
    world.insert_resource(crate::dynamic_lod::load(assets, &detail)?);
    world.insert_resource(detail);
    world.insert_resource(presets);
    settings.scroll_factor = values.scroll_factor;
    Ok((settings, preferences, values))
}

fn load_feedback(
    world: &mut World,
    assets: &VirtualAssets,
    simulation: &generals_sim::skirmish::Skirmish,
) -> Result<(), Box<dyn Error>> {
    let catalog = &simulation.catalog;
    // All remaining map loads have succeeded. Prepare these together so a failure
    // leaves the prior map's command presentation intact as well.
    let income = crate::income::load(assets)?;
    let money_crates = crate::income::map_crates::load(assets)?;
    let notifications = crate::notifications::load(assets)?;
    let weapon_fx = crate::weapon_fx::load(assets, catalog)?;
    let horde = crate::horde_decal::load(assets, catalog)?;
    let spectre = crate::spectre_decals::load(assets, simulation)?;
    let lockon = crate::lockon_cursor::load(assets, catalog)?;
    let attack = crate::attack_cursor::load(assets)?;
    let radius = crate::radius_cursor::load(assets)?;
    let feedback = selection_feedback::load(assets)?;
    let veterancy = crate::veterancy_feedback::load(assets)?;
    let waypoints = waypoint_display::load(assets)?;
    let bomb_icons = crate::sticky_bomb_icons::load(assets)?;
    let world_hover = crate::world_hover::load(assets)?;
    world.insert_resource(income);
    world.insert_resource(money_crates);
    world.insert_resource(notifications);
    world.insert_resource(weapon_fx);
    world.insert_resource(horde);
    world.insert_resource(spectre);
    world.insert_resource(lockon);
    world.insert_resource(attack);
    world.insert_resource(radius);
    world.insert_resource(feedback);
    world.insert_resource(veterancy);
    world.insert_resource(waypoints);
    world.insert_resource(bomb_icons);
    world.insert_resource(world_hover);
    world.insert_resource(crate::stealth_view::Cloaks::new());
    Ok(())
}

fn load_map_inputs(
    world: &World,
    root: &Path,
    map_name: &str,
) -> Result<
    (
        VirtualAssets,
        MapData,
        generals_assets::scripts::MapScripts,
        crate::weather_view::WeatherView,
    ),
    Box<dyn Error>,
> {
    let overlay = world.get_resource::<crate::content_overlay::ContentOverlay>();
    let assets = crate::content_overlay::assets(root, overlay)?;
    let bytes = assets.read(map_name)?.bytes;
    let bytes = generals_assets::map::decode(&bytes)?;
    let map = MapData::parse(&bytes)?;
    let scripts = generals_assets::scripts::map_scripts(&bytes)?;
    let previous_weather = world.get_resource::<crate::weather_view::WeatherView>();
    let (assets, weather) = load_map_overrides(assets, map_name, previous_weather)?;
    Ok((assets, map, scripts, weather))
}

fn load_scripts(
    assets: &VirtualAssets,
    metadata: &generals_assets::scripts::MapScripts,
    records: &[generals_assets::map::MapObject],
    layout: &generals_sim::skirmish::MapLayout,
    catalog: &[generals_sim::skirmish::UnitType],
    graph: &generals_sim::skirmish::OpponentMap,
    allow_preview: bool,
) -> Result<Vec<generals_sim::skirmish::map_scripts::Script>, Box<dyn Error>> {
    match crate::map_scripts::load(assets, metadata, records, layout, catalog, graph) {
        Ok(scripts) => Ok(scripts),
        Err(error) if allow_preview => {
            // Setup may display an unavailable preferred map. Its admission gate
            // prevents Start; accepting a playable map replaces this entire world.
            eprintln!("Map preview only; gameplay unavailable: {error}");
            Ok(Vec::new())
        }
        Err(error) => Err(error),
    }
}

fn configure_preview(
    ui: &mut control_bar::UiData,
    assets: &VirtualAssets,
    map_name: &str,
    properties: &std::collections::BTreeMap<String, generals_assets::map::MapValue>,
    terrain: &Terrain,
    layout: &generals_sim::skirmish::MapLayout,
) {
    let label = match properties.get("mapName") {
        Some(generals_assets::map::MapValue::Ascii(name)) if !name.is_empty() => ui.label(name),
        _ => map_name.rsplit('\\').next().unwrap_or(map_name),
    };
    ui.map_title = format!("{label} ({})", layout.starts.len());
    ui.map_preview = map_name.replace(".map", ".tga");
    ui.map_starts = layout
        .starts
        .iter()
        .map(|start| Vec2::from_array(start.position))
        .collect();
    ui.map_extent =
        Vec2::new(f32::from(terrain.width), f32::from(terrain.height)) * HeightMap::CELL_SIZE;
    // getMapPreviewImage leaves the original window blank if no preview loads.
    if let Ok(image) = crate::source_texture::load(assets, &ui.map_preview) {
        ui.textures.insert(
            ui.map_preview.clone(),
            crate::source_ui::encoded_image(image),
        );
    }
}

#[derive(Resource, Default)]
struct FramePacing {
    context: Option<(u8, u32, bool, bool)>,
    manual_step: bool,
    previous_rate: Option<f64>,
    previous_present: Option<bevy::window::PresentMode>,
    previous_focused: Option<bevy::winit::UpdateMode>,
}

impl FramePacing {
    fn configure(
        &mut self,
        speed: u8,
        generation: u32,
        running: bool,
        fixed: &mut Time<Fixed>,
        virtual_time: &mut Time<Virtual>,
    ) {
        let context = (speed, generation, running, virtual_time.is_paused());
        if self.context != Some(context) {
            fixed.discard_overstep(fixed.overstep());
            self.context = Some(context);
        }
        set_game_speed(fixed, virtual_time, speed);
        self.manual_step = running
            && !virtual_time.is_paused()
            && speed > crate::skirmish_preferences::MAX_LIMITED_GAME_SPEED;
        if self.manual_step {
            self.previous_rate
                .get_or_insert_with(|| virtual_time.relative_speed_f64());
            // TimeSystems must not add wall elapsed before the deliberate logic
            // step below. Time<Real> remains untouched for camera/input/audio.
            virtual_time.set_relative_speed_f64(0.0);
        } else if let Some(rate) = self.previous_rate.take() {
            virtual_time.set_relative_speed_f64(rate);
        }
    }

    fn presentation(
        &mut self,
        window: Option<&mut Window>,
        winit: Option<&mut bevy::winit::WinitSettings>,
    ) {
        if let Some(window) = window {
            let mode = if self.manual_step {
                self.previous_present.get_or_insert(window.present_mode);
                Some(bevy::window::PresentMode::AutoNoVsync)
            } else {
                self.previous_present.take()
            };
            if let Some(mode) = mode
                && window.present_mode != mode
            {
                window.present_mode = mode;
            }
        }
        if let Some(winit) = winit {
            let mode = if self.manual_step {
                self.previous_focused.get_or_insert(winit.focused_mode);
                Some(bevy::winit::UpdateMode::Continuous)
            } else {
                self.previous_focused.take()
            };
            if let Some(mode) = mode
                && winit.focused_mode != mode
            {
                winit.focused_mode = mode;
            }
        }
    }
}

fn configure_frame_pacing(app: &mut App) {
    // GameEngine permits at most one logic update per outer iteration.
    let timestep = app.world().resource::<Time<Fixed>>().timestep();
    app.world_mut()
        .resource_mut::<Time<Virtual>>()
        .set_max_delta(timestep);
    app.init_resource::<FramePacing>().add_systems(
        RunFixedMainLoop,
        uncapped_game_step.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
    );
}

fn game_speed_pacing(
    battle: Option<Res<Match>>,
    replay_controls: Option<Res<playtest_ui::replay_controls::Controls>>,
    mut pacing: ResMut<FramePacing>,
    mut fixed: ResMut<Time<Fixed>>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    winit: Option<ResMut<bevy::winit::WinitSettings>>,
) {
    if let Some(battle) = battle {
        let battle = battle.into_inner();
        // GameEngine::canUpdateRegularGameLogic advances every display iteration
        // during replay fast-forward, with the recorded logic step intact.
        let controls = replay_controls.map(Res::into_inner);
        let running = battle.started
            && !battle.paused
            && !controls.is_some_and(playtest_ui::replay_controls::Controls::logic_paused);
        let speed = if running
            && controls.is_some_and(playtest_ui::replay_controls::Controls::fast_forward)
        {
            crate::skirmish_preferences::UNLIMITED_GAME_SPEED
        } else {
            battle.game_speed
        };
        pacing.configure(
            speed,
            battle.generation,
            running,
            &mut fixed,
            &mut virtual_time,
        );
    } else {
        pacing.manual_step = false;
        pacing.context = None;
        let overstep = fixed.overstep();
        fixed.discard_overstep(overstep);
        if let Some(rate) = pacing.previous_rate.take() {
            virtual_time.set_relative_speed_f64(rate);
        }
    }
    pacing.presentation(
        windows.single_mut().ok().as_deref_mut(),
        winit.map(ResMut::into_inner),
    );
}

fn uncapped_game_step(
    pacing: Res<FramePacing>,
    mut fixed: ResMut<Time<Fixed>>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut time: ResMut<Time>,
) {
    if !pacing.into_inner().manual_step || virtual_time.is_paused() {
        return;
    }
    // Requested uncapped mode: exactly one native 1/30-second logic/render
    // step per application iteration, without a wall-clock Hz ceiling.
    let overstep = fixed.overstep();
    fixed.discard_overstep(overstep);
    virtual_time.advance_by(fixed.timestep());
    *time = virtual_time.as_generic();
    // Bevy's stock fixed runner consumes this one delta and restores Time.
}

fn set_game_speed(fixed: &mut Time<Fixed>, virtual_time: &mut Time<Virtual>, speed: u8) {
    // The original 61 endpoint maps to 1000 FPS. The requested uncapped extension
    // instead advances one native logic step for every application iteration.
    let fps = if speed > crate::skirmish_preferences::MAX_LIMITED_GAME_SPEED {
        f64::from(LOGIC_FRAMES_PER_SECOND)
    } else {
        f64::from(speed.max(crate::skirmish_preferences::MIN_GAME_SPEED))
    };
    let previous_timestep = fixed.timestep();
    fixed.set_timestep_hz(fps);
    if fixed.timestep() != previous_timestep {
        fixed.discard_overstep(fixed.overstep());
    }
    virtual_time.set_max_delta(fixed.timestep());
}

fn primary_window([width, height]: [u32; 2], diagnostic: bool) -> Window {
    Window {
        title: "Command & Conquer Generals: Zero Hour".into(),
        present_mode: bevy::window::PresentMode::AutoNoVsync,
        // An override makes bevy_winit request the initial window in physical pixels.
        resolution: bevy::window::WindowResolution::new(width, height)
            .with_scale_factor_override(1.0),
        // macOS withholds drawable frames from fully covered windows.
        window_level: if diagnostic {
            bevy::window::WindowLevel::AlwaysOnTop
        } else {
            bevy::window::WindowLevel::Normal
        },
        ..default()
    }
}

fn restore_monitor_scale(
    mut created: MessageReader<bevy::window::WindowCreated>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    _main_thread: bevy::ecs::system::NonSendMarker,
) {
    bevy::winit::WINIT_WINDOWS.with_borrow(|backend_windows| {
        for event in created.read() {
            if let Some(backend) = backend_windows.get_window(event.window)
                && let Ok(mut window) = windows.get_mut(event.window)
            {
                let actual = backend.inner_size();
                restore_created_window(
                    &mut window,
                    UVec2::new(actual.width, actual.height),
                    num_traits::ToPrimitive::to_f32(&backend.scale_factor())
                        .expect("native display scale fits f32"),
                );
            }
        }
    });
}

fn restore_created_window(window: &mut Window, physical: UVec2, scale_factor: f32) {
    // The physical creation request can be clamped by the OS. Keep the actual
    // client extent; repeating the request need not produce another resize event.
    window.resolution.set_scale_factor(scale_factor);
    window.resolution.set_scale_factor_override(None);
    window
        .resolution
        .set_physical_resolution(physical.x, physical.y);
}

fn initialize_app(app: &mut App, profile: bool, diagnostic: bool) {
    let size = app
        .world()
        .resource::<crate::options_preferences::Preferences>()
        .applied()
        .resolution;
    configure_lifecycle(app);
    app.insert_resource(Time::<Fixed>::from_hz(f64::from(LOGIC_FRAMES_PER_SECOND)))
        .insert_resource(crate::model_animation::Clock::new())
        .insert_resource(ClearColor(Color::srgb(0.08, 0.10, 0.12)));
    if profile {
        crate::render_performance::install(app);
    }
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some({
            let mut window = primary_window(size, profile || diagnostic);
            if std::env::args_os().any(|arg| arg == "--fullscreen") {
                window.mode = bevy::window::WindowMode::Fullscreen(
                    bevy::window::MonitorSelection::Primary,
                    bevy::window::VideoModeSelection::Current,
                );
            }
            window
        }),
        ..default()
    }))
    .add_plugins((
        crate::source_ui::SourceUiPlugin,
        crate::display_gamma::Plugin,
    ))
    .add_systems(First, restore_monitor_scale)
    .init_resource::<crate::light_environment::Frame>()
    .add_plugins(crate::source_material::SourceMaterialPlugin)
    .add_plugins(crate::tree_material::TreeMaterialPlugin)
    .add_plugins(crate::particles::SmudgePlugin)
    .add_plugins(crate::water_view::WaterPlugin)
    .add_plugins(crate::weather_view::WeatherPlugin)
    .add_plugins(crate::sorted_view::SortedPlugin)
    .add_plugins(crate::model_shadow_volume::ShadowVolumePlugin)
    .add_plugins(crate::occlusion::OcclusionPlugin)
    .add_plugins(crate::model_upload::Plugin)
    .add_systems(
        PostUpdate,
        playtest_view::prepared_meshes::upload_used.before(bevy::asset::AssetEventSystems),
    )
    .add_systems(
        PostUpdate,
        (
            crate::physical_debris::transform,
            crate::light_environment::update,
            selection_feedback::tint_models,
            crate::stealth_view::render,
        )
            .chain()
            .after(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
            .run_if(resource_exists::<Match>),
    )
    .add_plugins(playtest_ui::PromotionIconPlugin)
    .add_plugins(crate::source_audio::Plugin)
    .add_systems(
        Startup,
        (
            playtest_view::setup,
            playtest_ui::setup,
            input::setup,
            waypoint_display::setup,
            crate::move_hint::setup,
            crate::attack_cursor::setup,
            crate::radius_cursor::setup,
            crate::radar::setup.after(playtest_ui::setup),
            crate::notifications::setup,
        )
            .run_if(resource_exists::<Match>),
    );
    playtest_view::visibility_traversal::register(app);
    crate::source_material::mappers::register(app);
    crate::frame_stats::install(app);
    app.add_systems(
        Startup,
        playtest_ui::shell::setup.run_if(startup::shell_active),
    );
}

fn configure_lifecycle(app: &mut App) {
    #[cfg(target_os = "macos")]
    input::modifiers::install(app);
    configure_fixed_update(app);
    app.init_resource::<crate::persistence::Requests>()
        .init_resource::<crate::persistence::Status>()
        .init_resource::<saved_match::Runtime>();
    app.add_systems(
        PreUpdate,
        saved_match::process
            .after(startup::update)
            .after(maps::reload),
    );
    app.add_systems(PreUpdate, maps::reload.run_if(startup::playable));
    app.add_systems(
        PreUpdate,
        startup::update.run_if(resource_exists::<startup::Shell>),
    );
    app.add_systems(First, game_speed_pacing.before(bevy::time::TimeSystems));
    app.add_systems(Last, saved_match::finish_on_exit);
    app.add_systems(
        Last,
        crate::diagnostics::frame_time.run_if(resource_exists::<Match>),
    );
}

fn configure_fixed_update(app: &mut App) {
    app.init_resource::<playtest_ui::replay_controls::Controls>()
        .add_systems(FixedFirst, playtest_ui::replay_controls::fixed_first)
        .add_systems(FixedLast, playtest_ui::replay_controls::fixed_last);
    app.add_systems(
        FixedUpdate,
        (
            playtest_ui::result_tick.run_if(startup::playable),
            crate::source_audio::music_tick.run_if(startup::playable),
            (crate::weapon_fx::record, step).chain(),
            crate::terrain::changes::update,
            crate::source_audio::burning_tick,
            crate::stealth_view::record,
            crate::source_audio::container_tick,
            crate::source_audio::research_tick,
            crate::veterancy_feedback::record,
            crate::income::record,
            crate::income::map_crates::record,
            crate::particles::view_shake::prepare,
            crate::weapon_fx::record,
            crate::laser_beam::record,
            crate::particles::step,
            crate::notifications::record.run_if(startup::playable),
            crate::sabotage_feedback::record,
            crate::hijacker_feedback::record,
            crate::source_audio::strategy_tick,
        )
            .chain()
            .run_if(resource_exists::<Match>)
            .run_if(playtest_ui::replay_controls::fixed_admitted),
    );
}

fn configure_player_input(app: &mut App) {
    app.add_systems(
        Update,
        (
            (
                playtest_ui::name_input,
                (
                    crate::map_selection::pointer_input,
                    playtest_ui::options::pointer,
                    playtest_ui::setup_keyboard,
                    playtest_ui::buttons,
                    playtest_ui::options::update.in_set(playtest_ui::options::ApplyOptions),
                    playtest_ui::observer::right_buttons,
                    playtest_ui::observer::overlays,
                )
                    .chain(),
                playtest_ui::setup_controls,
                playtest_ui::result_keys,
                keyboard,
                (
                    playtest_ui::replay_controls::input,
                    playtest_ui::replay_controls::drag,
                )
                    .chain(),
                input::keyboard,
                playtest_ui::command_keys,
                camera_controls,
            )
                .chain()
                .run_if(startup::playable),
            update_camera,
            playtest_view::sync_pass_cameras,
            (crate::radar::input, input::pointer)
                .chain()
                .run_if(startup::playable),
            crate::diagnostics::update,
            (
                crate::radius_cursor::update,
                crate::attack_cursor::update,
                input::draw_region,
                waypoint_display::update,
            )
                .chain()
                .run_if(startup::playable),
            crate::model_animation::update_clock,
            crate::move_hint::update.run_if(startup::playable),
        )
            .chain()
            .run_if(resource_exists::<Match>),
    );
}

fn configure_app(app: &mut App) {
    configure_player_input(app);
    app.add_systems(
        Update,
        (
            (
                crate::weapon_fx::record,
                crate::tree_buffer::clear,
                crate::laser_beam::update_native,
            )
                .chain(),
            crate::sway::update.after(crate::graphics_settings::update),
            (
                playtest_view::render,
                crate::model_animation::initialize,
                crate::model_animation::initialize_world,
                playtest_view::ghosts::update,
            )
                .chain(),
            (
                crate::physical_debris::update,
                crate::physical_debris::animation::update,
            )
                .chain()
                .after(crate::model_animation::update_clock)
                .after(playtest_view::render),
            crate::aircraft_pose::update.after(playtest_view::render),
            crate::projectile_render::update,
            crate::projectile_stream::update,
            crate::weapon_fx::update,
            crate::weapon_fx::update_ropes,
            crate::scorch::update,
            (
                crate::model_animation::update,
                crate::model_animation::treads::update
                    .after(crate::model_animation::update)
                    .before(selection_feedback::tint_models),
                crate::model_animation::update_tracks.after(crate::graphics_settings::update),
                crate::particles::advance,
            )
                .chain(),
            (
                crate::particles::update,
                crate::w3d_emitter::update
                    .after(crate::weapon_fx::record)
                    .after(crate::model_animation::update_clock),
            )
                .chain(),
            crate::model_animation::attachments::update,
            crate::horde_decal::update,
            crate::model_animation::update_world,
            crate::model_animation::garrison::update,
            crate::laser_beam::update,
            crate::supply_presentation::update,
        )
            .chain()
            .after(crate::move_hint::update)
            .run_if(resource_exists::<Match>),
    );
    crate::model_shadows::configure(app);
    configure_presentation(app);
    playtest_ui::shell::configure(app);
    shell_map::configure(app);
    app.add_systems(Update, playtest_view::capture);
}

fn configure_ui_geometry(app: &mut App) {
    app.add_systems(
        Update,
        crate::graphics_settings::msaa::configure
            .run_if(resource_exists::<crate::options_preferences::Preferences>),
    );
    app.add_systems(
        Update,
        crate::graphics_settings::update
            .after(playtest_ui::options::ApplyOptions)
            .run_if(resource_exists::<crate::graphics_settings::GameLod>),
    );
    app.add_systems(
        Update,
        crate::source_texture::levels::update
            .after(crate::graphics_settings::update)
            .run_if(resource_exists::<crate::graphics_settings::GameLod>)
            .run_if(resource_exists::<crate::source_texture::levels::Textures>),
    );
    app.add_systems(
        Update,
        crate::source_material::terrain::update_noise
            .after(crate::model_animation::update_clock)
            .after(crate::graphics_settings::update)
            .run_if(resource_exists::<crate::source_material::terrain::Noise>)
            .run_if(resource_exists::<crate::graphics_settings::GameLod>)
            .run_if(resource_exists::<CameraRig>),
    );
    crate::fonts::configure(app);
    playtest_ui::library::configure(app);
    if cfg!(target_os = "macos") {
        app.add_systems(
            First,
            playtest_ui::window_geometry::reconcile_requested_size,
        );
    }
    app.add_systems(
        PostUpdate,
        (
            (
                playtest_ui::static_text::prepare,
                playtest_ui::command_tooltip::prepare,
                playtest_ui::window_geometry::update,
                playtest_ui::preview_border::update,
            )
                .chain()
                .before(bevy::ui::UiSystems::Prepare),
            (
                playtest_ui::static_text::align,
                playtest_ui::command_tooltip::align,
            )
                .chain()
                .after(bevy::ui::UiSystems::PostLayout),
            (
                playtest_ui::align_art,
                playtest_ui::align_command_popup_art,
                playtest_ui::artwork::align_entry_labels,
            )
                .chain()
                .after(bevy::ui::UiSystems::Layout)
                .before(bevy::ui::UiSystems::PostLayout),
        ),
    );
}

fn configure_world_effects(app: &mut App) {
    app.add_systems(
        PostUpdate,
        crate::dynamic_lod::update.run_if(resource_exists::<Match>),
    );
    app.add_systems(
        Update,
        (crate::world_hover::spawn, crate::world_hover::update)
            .chain()
            .after(input::pointer)
            .run_if(startup::playable)
            .run_if(resource_exists::<crate::world_hover::Style>),
    );
    app.add_systems(
        Update,
        (
            crate::spectre_decals::update,
            crate::lockon_cursor::update.run_if(startup::playable),
            crate::particle_uplink::update.after(crate::model_animation::update_world),
        )
            .run_if(resource_exists::<Match>),
    );
    app.add_systems(
        Update,
        crate::scenery_clear::update
            .after(crate::model_animation::update_world)
            .run_if(resource_exists::<Match>),
    );
    app.add_systems(
        Update,
        (
            selection_feedback::update_flashes,
            crate::stealth_view::fade,
        )
            .chain()
            .after(crate::sway::update)
            .before(playtest_view::render)
            .run_if(resource_exists::<Match>),
    );
}

fn configure_presentation(app: &mut App) {
    configure_ui_geometry(app);
    configure_world_effects(app);
    app.add_systems(
        Update,
        (
            (
                selection_feedback::health_bars,
                crate::sticky_bomb_icons::update,
                crate::veterancy_feedback::insignia,
                crate::veterancy_feedback::animations,
                crate::income::map_crates::animations,
                crate::income::update,
            )
                .chain(),
            playtest_view::placement,
            (playtest_ui::observer::update, playtest_ui::pictures).chain(),
            playtest_ui::cancellation_update,
            playtest_ui::ocl_timer_update,
            (
                playtest_ui::replay_controls::end_playback,
                playtest_ui::result_update,
                playtest_ui::replay_controls::present,
                playtest_ui::replay_controls::speed_text,
            )
                .chain(),
            crate::notifications::update,
            playtest_ui::promotion_icons,
            playtest_ui::promotion_panel,
            playtest_ui::update_command_icons,
            (playtest_ui::update, playtest_ui::update_pause).chain(),
            (
                (
                    playtest_ui::update_options,
                    playtest_ui::graphics_update,
                    playtest_ui::graphics_present,
                )
                    .chain(),
                playtest_ui::update_records,
                playtest_ui::option_labels,
                playtest_ui::option_checkbox,
                playtest_ui::option_boxes,
                playtest_ui::option_thumb,
            )
                .chain(),
            playtest_ui::promotion_transition,
            playtest_ui::appearance,
            playtest_ui::name_presentation,
            (
                crate::map_selection::update,
                crate::map_selection::update_setup_markers,
                playtest_ui::update_tooltips,
            )
                .chain(),
            (
                crate::radar::update,
                crate::radar::hero_update,
                crate::radar::view_box,
                crate::radar::event_update,
            )
                .chain(),
        )
            .chain()
            .after(crate::supply_presentation::update)
            .run_if(startup::playable),
    );
    app.add_systems(
        Update,
        (
            crate::particles::orientation::update,
            crate::visibility_view::update,
            crate::tree_buffer::draw.after(crate::graphics_settings::update),
        )
            .chain()
            .after(crate::supply_presentation::update)
            .run_if(resource_exists::<Match>),
    );
}

fn step(
    settings: (
        Res<control_bar::UiData>,
        Res<crate::options_preferences::Preferences>,
    ),
    mut battle: ResMut<Match>,
    mut mouse: ResMut<input::Mouse>,
    mut audio: ResMut<crate::source_audio::SourceAudio>,
    mut enemy_buildings: Local<crate::diagnostics::VictoryStructures>,
    timings: Option<Res<crate::render_performance::Timings>>,
    mut slow_tick: Local<Option<std::time::Instant>>,
) {
    let (data, preferences) = settings;
    let data = data.into_inner();
    let preferences = preferences.into_inner();
    let timings = timings.map(Res::into_inner);
    let _span = timings.map(|timings| timings.span("fixed_step"));
    if battle.started && !battle.paused {
        let started = std::time::Instant::now();
        // GAME_SHELL runs map scripts, AI and presentation without a player's
        // command stream, selection or replay recorder.
        if battle.simulation.is_shell() {
            battle.simulation.step();
            audio.map_script_actions(&battle.simulation.take_map_script_audio());
            return;
        }
        battle
            .simulation
            .set_retaliation(0, preferences.applied().retaliation);
        input::commands::step(&mut battle, &mut mouse);
        battle.apply_bike_selections();
        input::apply_spectre_selections(&mut battle);
        audio.map_script_actions(&battle.simulation.take_map_script_audio());
        crate::diagnostics::simulation_time(&battle.simulation, started.elapsed(), &mut slow_tick);
        mouse.refresh_idle_workers(&battle.simulation, battle.generation);
        enemy_buildings.log_elimination(&battle);
        deselect_sniped_vehicle(&mut battle);
    }
    let battle = battle.into_inner();
    battle.selected.retain(|&id| {
        battle.simulation.entities.get(id).is_some_and(|unit| {
            unit.selectable(&battle.simulation.catalog[unit.type_index])
                && (!data.units[unit.type_index].structure_inventory
                    || unit.owner == 0
                    || unit.owner == battle.simulation.neutral_owner())
        })
    });
    if battle.selected.is_empty() {
        battle.placing = None;
        mouse.pending_command = input::CommandMode::Normal;
    }
}

fn deselect_sniped_vehicle(battle: &mut Match) {
    battle.selected.retain(|id| {
        !battle
            .simulation
            .presentation
            .pilot_events
            .iter()
            .any(|event| event.object == *id)
    });
}

fn keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut battle: ResMut<Match>,
    mut menu: ResMut<playtest_ui::Menu>,
    mut mouse: ResMut<input::Mouse>,
    promotions: Res<playtest_ui::PromotionTransition>,
) {
    if menu.library_open() {
        return;
    }
    let keys = keys.into_inner();
    let promotions = promotions.into_inner();
    if menu.options_open {
        return;
    }
    if battle.simulation.end_game_at.is_some() {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) && battle.promotions_open && promotions.visible() {
        battle.promotions_open = false;
        return;
    }
    if keys.just_pressed(KeyCode::Escape)
        && !matches!(mouse.pending_command, input::CommandMode::Normal)
    {
        mouse.pending_command = input::CommandMode::Normal;
        return;
    }
    if keys.just_pressed(KeyCode::Escape) && battle.placing.take().is_none() && battle.started {
        menu.clear_confirmation();
        battle.paused = !battle.paused;
    }
    if !battle.started || battle.paused {
        return;
    }
    // The installed STOP meta mapping is S/DOWN/NONE. Its separate DOWN event
    // remains native behavior even when the selected Stop button also binds UP.
    if keys.just_pressed(KeyCode::KeyS)
        && !keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ])
    {
        input::commands::enqueue(
            &mut battle,
            Some(&mouse),
            input::commands::Kind::Action(crate::control_bar::CommandAction::Stop),
        );
    }
}

pub use camera_controls::{camera_controls, update_camera};

#[cfg(local_validation)]
pub const MAP_NAME: &str = "Maps\\Tournament Desert\\Tournament Desert.map";

pub const FOUR_PLAYER_MAP: &str = "Maps\\Fallen Empire\\Fallen Empire.map";

pub fn run(root: &Path, overlay: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    let mut app = App::new();
    if let Some(path) = overlay {
        app.insert_resource(crate::content_overlay::ContentOverlay::load(root, path)?);
    }
    let preferences =
        crate::skirmish_preferences::Preferences::load(&root.join("UserData/Options.ini"), 30)?;
    let map_path = preferences.map_path().unwrap_or(FOUR_PLAYER_MAP);
    startup::run(app, root, map_path, started)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/installed_display_preference_uses_physical_pixels_and_native_cursor_scale.rs"
    ));

    #[test]
    fn native_window_creation_uses_observed_client_size_including_os_clamps() {
        let requested = UVec2::new(3600, 2260);
        for factor in [1.0, 1.25, 2.0] {
            for actual in [requested, UVec2::new(3600, 2196), UVec2::new(1700, 1000)] {
                let mut window = primary_window(requested.to_array(), false);
                window
                    .resolution
                    .set_scale_factor_and_apply_to_physical_size(factor);
                restore_created_window(&mut window, actual, factor);
                assert_eq!(window.physical_size(), actual);
                assert_eq!(window.size(), actual.as_vec2() / factor);
                assert_eq!(window.scale_factor().to_bits(), factor.to_bits());
                assert!(window.resolution.scale_factor_override().is_none());
                // The bottom-right visible client pixel must remain the same pixel
                // after the backend physical -> logical -> UI physical conversion.
                let point = actual.as_vec2() - Vec2::splat(0.5);
                window.set_physical_cursor_position(Some(point.as_dvec2()));
                assert_eq!(window.physical_cursor_position(), Some(point));
                assert_eq!(window.cursor_position().unwrap() * factor, point);
            }
        }
    }

    #[test]
    fn native_game_speed_changes_pacing_without_catchup_bursts() {
        for (speed, frames, expected) in
            [(15, 120, 15), (30, 120, 30), (60, 120, 60), (61, 120, 120)]
        {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(Time::<Fixed>::from_hz(30.0))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(
                    8_333_334,
                )));
            install_test_pacing(&mut app, speed);
            app.update();
            let timestep = app.world().resource::<Time<Fixed>>().timestep();
            let initial = app.world().resource::<Time<Fixed>>().elapsed();
            for _ in 0..frames {
                app.update();
            }
            assert_eq!(
                app.world().resource::<Time<Fixed>>().elapsed(),
                initial + timestep * expected
            );
        }
    }

    #[derive(Resource)]
    struct TestPacing {
        speed: u8,
        generation: u32,
        running: bool,
    }

    fn install_test_pacing(app: &mut App, speed: u8) {
        configure_frame_pacing(app);
        app.insert_resource(TestPacing {
            speed,
            generation: 0,
            running: true,
        });
        app.add_systems(
            First,
            (|control: Res<TestPacing>,
              mut pacing: ResMut<FramePacing>,
              mut fixed: ResMut<Time<Fixed>>,
              mut virtual_time: ResMut<Time<Virtual>>| {
                let control = control.into_inner();
                pacing.configure(
                    control.speed,
                    control.generation,
                    control.running,
                    &mut fixed,
                    &mut virtual_time,
                );
            })
            .before(bevy::time::TimeSystems),
        );
    }

    fn app_game_speed(app: &mut App, speed: u8) {
        if let Some(mut control) = app.world_mut().get_resource_mut::<TestPacing>() {
            control.speed = speed;
        } else {
            install_test_pacing(app, speed);
        }
    }

    #[test]
    fn faster_game_speed_does_not_replay_shell_time_after_transition_or_pause() {
        for speed in [15, 30] {
            for paused in [false, true] {
                let mut app = App::new();
                app.add_plugins(MinimalPlugins).insert_resource(
                    TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)),
                );
                app_game_speed(&mut app, speed);
                app.update();
                app.update();
                assert_eq!(
                    app.world().resource::<Time<Fixed>>().overstep(),
                    Duration::from_millis(20)
                );
                assert_eq!(
                    app.world().resource::<Time<Fixed>>().elapsed(),
                    Duration::ZERO
                );
                if paused {
                    app.world_mut().resource_mut::<Time<Virtual>>().pause();
                    app.update();
                }
                app_game_speed(&mut app, 61);
                if paused {
                    app.update();
                    assert_eq!(
                        app.world().resource::<Time<Fixed>>().elapsed(),
                        Duration::ZERO
                    );
                    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
                }
                app.update();
                assert_eq!(
                    app.world().resource::<Time<Fixed>>().elapsed(),
                    Duration::from_nanos(33_333_333),
                    "old speed {speed}, paused {paused}: fastest must execute at most one new logic update"
                );
            }
        }
    }

    #[test]
    fn unchanged_game_speed_preserves_fractional_clock_progress() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                20,
            )));
        app_game_speed(&mut app, 30);
        app.update();
        for _ in 0..5 {
            app_game_speed(&mut app, 30);
            app.update();
        }
        assert_eq!(
            app.world().resource::<Time<Fixed>>().elapsed(),
            Duration::from_nanos(99_999_999)
        );
        assert_eq!(
            app.world().resource::<Time<Fixed>>().overstep(),
            Duration::from_nanos(1)
        );
    }

    #[test]
    fn uncapped_iterations_have_one_native_step_and_matching_presentation_time() {
        for elapsed in [
            Duration::ZERO,
            Duration::from_nanos(100),
            Duration::from_micros(500),
            Duration::from_millis(16),
            Duration::from_secs(10),
        ] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(TimeUpdateStrategy::ManualDuration(elapsed));
            install_test_pacing(&mut app, 61);
            app.update();
            let began = app.world().resource::<Time<Fixed>>().elapsed();
            let virtual_began = app.world().resource::<Time<Virtual>>().elapsed();
            let real_began = app.world().resource::<Time<Real>>().elapsed();
            for iteration in 1..=12 {
                app.update();
                let fixed = app.world().resource::<Time<Fixed>>();
                let virtual_time = app.world().resource::<Time<Virtual>>();
                assert_eq!(
                    fixed.elapsed().checked_sub(began).unwrap(),
                    Duration::from_nanos(33_333_333) * iteration
                );
                assert_eq!(
                    virtual_time.elapsed().checked_sub(virtual_began).unwrap(),
                    fixed.elapsed().checked_sub(began).unwrap()
                );
                assert_eq!(virtual_time.delta(), fixed.timestep());
                assert_eq!(app.world().resource::<Time>().delta(), fixed.timestep());
                assert_eq!(fixed.overstep(), Duration::ZERO);
                assert_eq!(
                    app.world()
                        .resource::<Time<Real>>()
                        .elapsed()
                        .checked_sub(real_began)
                        .unwrap(),
                    elapsed * iteration
                );
            }
        }
    }

    #[test]
    fn uncapped_restores_normal_rate_and_preserves_external_pause_and_reset() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(5)));
        install_test_pacing(&mut app, 61);
        app.update();
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        let frozen = app.world().resource::<Time<Fixed>>().elapsed();
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().resource::<Time<Virtual>>().is_paused());
        assert_eq!(app.world().resource::<Time<Fixed>>().elapsed(), frozen);
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.update();
        assert_eq!(
            app.world()
                .resource::<Time<Fixed>>()
                .elapsed()
                .checked_sub(frozen)
                .unwrap(),
            Duration::from_nanos(33_333_333)
        );
        app_game_speed(&mut app, 30);
        app.update();
        assert_eq!(
            app.world()
                .resource::<Time<Virtual>>()
                .relative_speed_f64()
                .to_bits(),
            1.0_f64.to_bits()
        );
        assert_eq!(
            app.world().resource::<Time<Fixed>>().overstep(),
            Duration::from_millis(5)
        );
        {
            let mut control = app.world_mut().resource_mut::<TestPacing>();
            control.generation += 1;
            control.running = false;
        }
        app.update();
        assert_eq!(
            app.world().resource::<Time<Fixed>>().overstep(),
            Duration::from_millis(5)
        );
        app.world_mut().resource_mut::<TestPacing>().running = true;
        app_game_speed(&mut app, 61);
        let before = app.world().resource::<Time<Fixed>>().elapsed();
        app.update();
        assert_eq!(
            app.world()
                .resource::<Time<Fixed>>()
                .elapsed()
                .checked_sub(before)
                .unwrap(),
            Duration::from_nanos(33_333_333)
        );
    }

    #[test]
    fn uncapped_window_policy_restores_prior_modes_and_supports_headless() {
        use bevy::{
            window::PresentMode,
            winit::{UpdateMode, WinitSettings},
        };
        let mut pacing = FramePacing {
            manual_step: true,
            ..default()
        };
        pacing.presentation(None, None);
        let mut window = Window {
            present_mode: PresentMode::Fifo,
            ..default()
        };
        let mut winit = WinitSettings::desktop_app();
        let prior = winit.focused_mode;
        let background = winit.unfocused_mode;
        pacing.presentation(Some(&mut window), Some(&mut winit));
        assert_eq!(window.present_mode, PresentMode::AutoNoVsync);
        assert_eq!(winit.focused_mode, UpdateMode::Continuous);
        assert_eq!(winit.unfocused_mode, background);
        pacing.presentation(Some(&mut window), Some(&mut winit));
        pacing.manual_step = false;
        pacing.presentation(Some(&mut window), Some(&mut winit));
        assert_eq!(window.present_mode, PresentMode::Fifo);
        assert_eq!(winit.focused_mode, prior);
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/installed_uncapped_installed_match_advances_actual_animation_clock_without_wall_time.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/installed_aircraft_crash_capture_starts_the_match_before_preparing_paid_actors.rs"
    ));

    #[test]
    fn slow_rendering_cannot_age_a_native_one_frame_effect_before_drawing() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Time::<Fixed>::from_hz(30.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
        configure_frame_pacing(&mut app);
        app.update();
        let timestep = app.world().resource::<Time<Fixed>>().timestep();
        for frame in 1..=12 {
            app.update();
            assert_eq!(
                app.world().resource::<Time<Fixed>>().elapsed(),
                timestep * frame
            );
        }
        app.insert_resource(TimeUpdateStrategy::ManualDuration(timestep / 3));
        for _ in 0..6 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<Time<Fixed>>().elapsed(),
            timestep * 14
        );
    }
}

#[cfg(all(test, local_validation))]
mod crawler_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/crawler_tests.rs"
    ));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest/validation.rs"
));

#[cfg(all(test, local_validation))]
mod replay_controls_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/replay_controls.rs"
    ));
}
