//! Map admission, original assets and simulation preparation for a local world.
use super::{
    CameraSettings, Error, HeightMap, LoadConfiguration, MapData, Match, OpponentDifficulty, Path,
    Skirmish, Terrain, VirtualAssets, control_bar, input, playtest_view, saved_match,
    selection_feedback, shell_map, skirmish_data, startup, waypoint_display, world_data,
};
use bevy::prelude::*;

pub(super) fn load_map_configured(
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
    let move_hints = crate::hud::move_hint::load(&assets, map.lighting.as_ref())?;
    let mouse = load_mouse(&assets, root, &data.types, &values)?;
    report("controls")?;
    let (mut animations, projectiles) = load_unit_art(&assets, &mut data, &world_objects)?;
    let detail = world.resource::<crate::settings::graphics_settings::GameLod>();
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
            crate::content::opponent_data::load_for_factions(
                assets,
                map,
                configuration.factions,
                metadata,
            )
        })
        .transpose()?;
    let script_map = crate::content::opponent_data::map_data(map)?;
    Ok((opponent, script_map))
}

fn load_mouse(
    assets: &VirtualAssets,
    root: &Path,
    catalog: &[generals_sim::skirmish::UnitType],
    values: &crate::settings::options_preferences::Values,
) -> Result<input::Mouse, Box<dyn Error>> {
    let mut mouse = input::load(assets, &root.join("UserData/Options.ini"), catalog)?;
    mouse.set_alternate_mouse(values.alternate_mouse);
    mouse.set_double_click_attack_move(values.double_click_attack_move);
    Ok(mouse)
}

pub(super) fn prepare_simulation(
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
    previous_weather: Option<&crate::world::weather_view::WeatherView>,
) -> Result<(VirtualAssets, crate::world::weather_view::WeatherView), Box<dyn Error>> {
    let baseline = crate::world::weather_view::data::load(&assets)?;
    let map_ini = world_data::map_content(&assets, map_name)?;
    let overrides_weather = map_ini
        .effective_files
        .iter()
        .any(|asset| asset.path.eq_ignore_ascii_case("data/ini/weather.ini"));
    let assets = assets.with_map_ini_provenance(map_ini.effective_files, map_ini.raw_sources)?;
    let weather = crate::world::weather_view::WeatherView::load(
        &assets,
        baseline,
        overrides_weather,
        previous_weather,
    )?;
    Ok((assets, weather))
}

pub(super) fn load_navigation(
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

pub(super) fn load_map_world(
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
        crate::content::shell_scripts::load_startup(metadata, &data.types, assets)?
            .apply(&mut layout);
        layout.scripts = crate::content::shell_scripts::load(
            metadata,
            records,
            &data.types,
            script_map,
            terrain,
            assets,
        )?;
        return Ok((layout, objects));
    }
    crate::content::map_scripts::load_startup(metadata, &data.types, assets)?.apply(&mut layout);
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

pub(super) fn load_unit_art(
    assets: &VirtualAssets,
    data: &mut skirmish_data::SkirmishData,
    objects: &playtest_view::WorldObjects,
) -> Result<
    (
        crate::model_animation::Animations,
        crate::effects::projectile_render::Projectiles,
    ),
    Box<dyn Error>,
> {
    let mut animations = crate::model_animation::load(assets, &mut data.models, &data.types)?;
    animations.load_world(assets, &mut data.models, objects)?;
    animations.bind_logical_bones(&mut data.types);
    let projectiles =
        crate::content::projectile_data::load(assets, &mut data.types, &data.models, &animations)?;
    Ok((animations, projectiles))
}

fn load_environment_effects(
    assets: &VirtualAssets,
    catalog: &[generals_sim::skirmish::UnitType],
    root: &Path,
    scripts: &[generals_sim::skirmish::map_scripts::Script],
    values: &crate::settings::options_preferences::Values,
    world_objects: &playtest_view::WorldObjects,
    animations: &crate::model_animation::Animations,
) -> Result<
    (
        crate::source_audio::SourceAudio,
        crate::effects::particles::Particles,
        crate::world::tree_buffer::shadows::Shadows,
    ),
    Box<dyn Error>,
> {
    let tree_shadows = crate::world::tree_buffer::shadows::load(
        assets,
        world_objects
            .0
            .iter()
            .any(|object| object.tree_data.is_some())
            || !animations.tree_draws.is_empty(),
    )?;
    let effects = crate::world::tree_buffer::effect_names(world_objects, animations);
    let mut audio = load_map_audio(assets, catalog, root, scripts, values)?;
    audio.load_position_sounds(assets, &effects)?;
    let particles =
        crate::effects::particles::load_with_position_effects(assets, catalog, &effects)?;

    Ok((audio, particles, tree_shadows))
}

fn load_map_audio(
    assets: &VirtualAssets,
    catalog: &[generals_sim::skirmish::UnitType],
    root: &Path,
    scripts: &[generals_sim::skirmish::map_scripts::Script],
    values: &crate::settings::options_preferences::Values,
) -> Result<crate::source_audio::SourceAudio, Box<dyn Error>> {
    // Projectile modules supply the Bunker Buster object-FX audio dependencies.
    let mut audio = crate::source_audio::load(assets, catalog, &root.join("UserData/Options.ini"))?;
    audio.load_map_sounds(assets, scripts)?;
    audio.apply_volumes(values.music, values.sound, values.sound3d, values.voice);
    audio.apply_money_transaction_volume(values.money_transaction_volume);
    Ok(audio)
}

pub(super) struct UnitEffects {
    particle_uplink: crate::effects::particle_uplink::Presentation,
    emitters: crate::effects::w3d_emitter::Definitions,
    lasers: crate::effects::laser_beam::Lasers,
    streams: crate::effects::projectile_stream::Streams,
    garrison_guns: crate::model_animation::garrison::Guns,
    orientation: crate::effects::particles::orientation::Orientation,
    debris: crate::effects::physical_debris::Models,
}

impl UnitEffects {
    fn insert(self, world: &mut World) {
        crate::effects::w3d_emitter::replace_scene(world, self.emitters);
        world.insert_resource(self.debris);
        world.insert_resource(self.particle_uplink);
        world.insert_resource(self.lasers);
        world.init_resource::<crate::world::structure_view::Structures>();
        world.init_resource::<crate::world::sway::Sway>();
        world.insert_resource(self.streams);
        world.insert_resource(self.orientation);
        world.insert_resource(self.garrison_guns);
    }
}

pub(super) fn load_unit_effects(
    assets: &VirtualAssets,
    data: &mut skirmish_data::SkirmishData,
) -> Result<UnitEffects, Box<dyn Error>> {
    let emitters = crate::effects::w3d_emitter::load(assets, &data.types, &data.models)?;
    let lasers = crate::effects::laser_beam::load(assets, &data.types)?;
    let streams = crate::effects::projectile_stream::load(assets, &data.types)?;
    let garrison_guns = crate::model_animation::garrison::load(assets, &mut data.models)?;
    let orientation = crate::effects::particles::orientation::load(assets, &mut data.models)?;
    let debris = crate::effects::physical_debris::load(assets, &data.types, &mut data.models)?;
    let particle_uplink = crate::effects::particle_uplink::load(assets, &data.types)?;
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
    water: crate::world::water_view::WaterView,
    fog: crate::world::visibility_view::Fog,
    radar: crate::hud::radar::Radar,
    casters: crate::models::model_shadows::Casters,
    occlusion: crate::render::occlusion::Settings,
}

impl MapScene {
    fn prepare_ground_effects(
        &self,
        objects: &[generals_assets::map::MapObject],
        scorches: &mut crate::effects::scorch::Scorches,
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
        shadows: crate::world::tree_buffer::shadows::Shadows,
        weather: crate::world::weather_view::WeatherView,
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
    let fog = crate::world::visibility_view::Fog::load(assets)?;
    let radar = crate::hud::radar::Radar::load(assets, terrain, triggers)?;
    let mut models =
        playtest_view::Models::load(assets, source, &settings.time_of_day, terrain, lighting)
            .map_err(|error| format!("Original world models: {error}"))?;
    models.load_roads(assets, objects, terrain)?;
    let water = crate::world::water_view::WaterView::load(
        assets,
        triggers,
        terrain,
        models.water_lighting(),
        &settings.time_of_day,
    )?;
    let occlusion = crate::render::occlusion::load(assets)?;
    let casters = crate::models::model_shadows::load(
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
    if let Some(maps) = world.get_resource::<crate::content::map_selection::MapSelection>() {
        maps.load_previews(assets, &mut ui);
    }
    Ok(ui)
}

pub(super) fn map_settings(
    world: &mut World,
    assets: &VirtualAssets,
    root: &Path,
    visibility: &mut generals_sim::skirmish::visibility::VisibilityRules,
) -> Result<
    (
        CameraSettings,
        Option<crate::settings::options_preferences::Preferences>,
        crate::settings::options_preferences::Values,
    ),
    Box<dyn Error>,
> {
    let mut settings = world_data::camera_settings(assets, root)?;
    let preferences =
        if world.contains_resource::<crate::settings::options_preferences::Preferences>() {
            None
        } else {
            Some(crate::settings::options_preferences::Preferences::load(
                assets,
                &root.join("UserData/Options.ini"),
            )?)
        };
    let selected = preferences
        .as_ref()
        .unwrap_or_else(|| world.resource::<crate::settings::options_preferences::Preferences>());
    // GlobalData::parseGameDataDefinition applies OptionPreferences after INI overrides.
    visibility.enable_player_observer = selected.player_observer_enabled();
    let values = selected.applied().clone();
    let presets = crate::settings::graphics_settings::Presets::load(assets)?;
    let detail = presets.current(
        selected,
        world.get_resource::<crate::settings::graphics_settings::GameLod>(),
    );
    world.insert_resource(crate::render::dynamic_lod::load(assets, &detail)?);
    world.insert_resource(detail);
    world.insert_resource(presets);
    settings.scroll_factor = values.scroll_factor;
    Ok((settings, preferences, values))
}

pub(super) fn load_feedback(
    world: &mut World,
    assets: &VirtualAssets,
    simulation: &generals_sim::skirmish::Skirmish,
) -> Result<(), Box<dyn Error>> {
    let catalog = &simulation.catalog;
    // All remaining map loads have succeeded. Prepare these together so a failure
    // leaves the prior map's command presentation intact as well.
    let income = crate::hud::income::load(assets)?;
    let money_crates = crate::hud::income::map_crates::load(assets)?;
    let notifications = crate::hud::notifications::load(assets)?;
    let weapon_fx = crate::effects::weapon_fx::load(assets, catalog)?;
    let horde = crate::effects::horde_decal::load(assets, catalog)?;
    let spectre = crate::effects::spectre_decals::load(assets, simulation)?;
    let lockon = crate::hud::lockon_cursor::load(assets, catalog)?;
    let attack = crate::hud::attack_cursor::load(assets)?;
    let radius = crate::hud::radius_cursor::load(assets)?;
    let feedback = selection_feedback::load(assets)?;
    let veterancy = crate::hud::veterancy_feedback::load(assets)?;
    let waypoints = waypoint_display::load(assets)?;
    let bomb_icons = crate::hud::sticky_bomb_icons::load(assets)?;
    let world_hover = crate::hud::world_hover::load(assets)?;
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
    world.insert_resource(crate::world::stealth_view::Cloaks::new());
    Ok(())
}

pub(super) fn load_map_inputs(
    world: &World,
    root: &Path,
    map_name: &str,
) -> Result<
    (
        VirtualAssets,
        MapData,
        generals_assets::scripts::MapScripts,
        crate::world::weather_view::WeatherView,
    ),
    Box<dyn Error>,
> {
    let overlay = world.get_resource::<crate::content::content_overlay::ContentOverlay>();
    let assets = crate::content::content_overlay::assets(root, overlay)?;
    let bytes = assets.read(map_name)?.bytes;
    let bytes = generals_assets::map::decode(&bytes)?;
    let map = MapData::parse(&bytes)?;
    let scripts = generals_assets::scripts::map_scripts(&bytes)?;
    let previous_weather = world.get_resource::<crate::world::weather_view::WeatherView>();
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
    match crate::content::map_scripts::load(assets, metadata, records, layout, catalog, graph) {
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
            crate::render::source_ui::encoded_image(image),
        );
    }
}
