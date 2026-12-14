//! Original map choice reloads every map-dependent world before returning to setup.
use super::{CameraRig, LoadConfiguration, Match, load_map_configured};
#[cfg(local_validation)]
use super::{ScreenCapture, load_map};
#[cfg(any(test, local_validation))]
use crate::content::map_selection::Admission;
use crate::{
    content::map_selection::MapSelection, content::world_data, control_bar::UiData, playtest_ui,
    playtest_view,
};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use generals_assets::{map::MapData, virtual_assets::VirtualAssets};
use std::{
    error::Error,
    path::{Path, PathBuf},
};

#[derive(Resource)]
pub(super) struct Location(pub(super) PathBuf);

#[cfg(local_validation)]
pub(super) fn initialize(world: &mut World, root: &Path, path: &str) -> Result<(), Box<dyn Error>> {
    let assets = crate::content::content_overlay::assets(
        root,
        world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )?;
    let mut selection =
        crate::content::map_selection::load(&assets, &mut world.resource_mut::<UiData>(), path)?;
    for (path, reason) in &selection.rejected {
        eprintln!("Map metadata unavailable: {path}: {reason}");
    }
    let definitions = world_data::object_definitions(&assets)?;
    let settings = world_data::camera_settings(&assets, root)?;
    // Native MapUtil catalogs metadata without loading every map's gameplay.
    // The startup scene may allow script previews, so validate the current map
    // strictly before allowing Start; other maps are checked when requested.
    let entry = &mut selection.maps[selection.current];
    entry.admission =
        match candidate_preflight(world, root, &assets, &entry.path, &settings, &definitions) {
            Ok(()) => Admission::Verified,
            Err(error) => {
                eprintln!("Map unavailable: {}: {error}", entry.path);
                Admission::Rejected(error.to_string())
            }
        };
    world
        .resource_mut::<UiData>()
        .map_title
        .clone_from(&selection.maps[selection.current].title);
    world.insert_resource(selection);
    world.insert_resource(Location(root.to_owned()));
    Ok(())
}

fn candidate_preflight(
    world: &World,
    root: &Path,
    assets: &VirtualAssets,
    path: &str,
    settings: &world_data::CameraSettings,
    definitions: &std::collections::BTreeMap<String, generals_assets::content::Declaration>,
) -> Result<(), Box<dyn Error>> {
    let overrides = world_data::map_content(assets, path)?;
    if overrides.effective_files.is_empty() {
        return preflight(assets, path, settings, definitions);
    }
    let effective = crate::content::content_overlay::assets(
        root,
        world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )?
    .with_map_ini_provenance(overrides.effective_files, overrides.raw_sources)?;
    let definitions = world_data::object_definitions(&effective)?;
    let settings = world_data::camera_settings(&effective, root)?;
    preflight(&effective, path, &settings, &definitions)
}

fn preflight(
    assets: &VirtualAssets,
    path: &str,
    settings: &world_data::CameraSettings,
    definitions: &std::collections::BTreeMap<String, generals_assets::content::Declaration>,
) -> Result<(), Box<dyn Error>> {
    let bytes = assets.read(path)?.bytes;
    let bytes = generals_assets::map::decode(&bytes)?;
    let map = MapData::parse(&bytes)?;
    let mut data = crate::skirmish_data::load(assets, &map.objects)?;
    let types = &data.types;
    let mut scripts = generals_assets::scripts::map_scripts(&bytes)?;
    let startup = crate::content::map_scripts::load_startup(&scripts, types, assets)?;
    world_data::map_labels(assets, path, &mut std::collections::BTreeMap::new())?;
    crate::world::water_view::data::load(assets, &settings.time_of_day, [1.0; 3])?;
    crate::world::weather_view::data::load(assets)?;
    world_data::validate_map_objects(&map.objects, definitions, types)?;
    let opponent =
        crate::content::opponent_data::load_for_factions(assets, &map, &[], &mut scripts)
            .map_err(|error| format!("Map AI: {error}"))?;
    let graph = crate::content::opponent_data::map_data(&map)?;
    let terrain = crate::world::terrain::Terrain::new(
        map.heightmap,
        map.tiles,
        settings.adjust_cliffs,
        settings.three_way_blends,
    )?;
    crate::world::road_view::load(assets, &map.objects, &terrain)?;
    let mut movement = terrain
        .classify_movement(&map.triggers, &map.objects)
        .map_err(|error| format!("Map navigation: {error}"))?;
    terrain.configure_build_restrictions(assets, &mut movement)?;
    let regular_bridges =
        world_data::install_bridges(assets, &map.objects, &terrain, &mut movement)?;
    crate::skirmish_data::railroad::validate_map(&graph, &map.objects, types, &terrain)?;
    let (mut layout, _) = world_data::load(
        assets,
        &map.objects,
        &terrain,
        types,
        &mut data.models,
        map.lighting.as_ref().map(|lighting| lighting.time_of_day),
    )
    .map_err(|error| format!("Placed map objects: {error}"))?;
    for model in &data.models {
        crate::models::model_render::parts(model)
            .map_err(|error| format!("Original world models: {error}"))?;
    }
    layout.regular_bridges = regular_bridges;
    layout.map_sides = startup.sides;
    layout.map_teams = startup.teams;
    layout.map_build_lists = startup.build_lists;
    layout.map_template_order = startup.template_order;
    crate::content::map_scripts::load(assets, &scripts, &map.objects, &layout, types, &graph)?;
    if !(2..=8).contains(&layout.starts.len()) {
        return Err("original skirmish map must have two to eight start positions".into());
    }
    for [from, to] in &map.waypoint_links {
        if [from, to].into_iter().any(|id| {
            !opponent
                .map
                .waypoints
                .iter()
                .any(|waypoint| waypoint.id == *id)
        }) {
            return Err("map waypoint link references an absent waypoint".into());
        }
    }
    Ok(())
}

#[cfg(any(test, local_validation))]
fn require_official_maps(
    entries: &[crate::content::map_selection::MapEntry],
) -> Result<(), Box<dyn Error>> {
    let official: Vec<_> = entries
        .iter()
        .filter(|entry| !entry.path.starts_with("user-maps/"))
        .collect();
    if official.len() != 62 {
        return Err(format!(
            "Expected 62 official Zero Hour skirmish maps, found {}",
            official.len()
        )
        .into());
    }
    let rejected: Vec<_> = official
        .iter()
        .filter(|entry| !entry.admission.is_verified())
        .map(|entry| {
            format!(
                "{}: {}",
                entry.path,
                entry.admission.rejection().unwrap_or("not checked")
            )
        })
        .collect();
    if !rejected.is_empty() {
        return Err(format!("Official maps failed admission:\n{}", rejected.join("\n")).into());
    }
    Ok(())
}

#[cfg(test)]
mod admission_tests {
    use super::*;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_all_original_skirmish_maps_admit_load_and_initialize_every_player_slot.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_original_twilight_flame_missing_outer_perimeter_starts_all_eight_players_and_restarts.rs"
    ));

    #[test]
    fn official_census_cannot_succeed_by_silently_filtering_rejected_maps() {
        let mut entries: Vec<_> = (0..62)
            .map(|index| crate::content::map_selection::MapEntry {
                path: format!("maps/map{index}/map{index}.map"),
                title: String::new(),
                preview: String::new(),
                capacity: 2,
                extent: Vec2::ONE,
                starts: Vec::new(),
                supplies: Vec::new(),
                tech: Vec::new(),
                admission: Admission::Verified,
            })
            .collect();
        assert!(require_official_maps(&entries).is_ok());
        entries[40].admission = Admission::Rejected("unbound original module".into());
        let error = require_official_maps(&entries).unwrap_err().to_string();
        assert!(error.contains("maps/map40/map40.map: unbound original module"));
        entries[40].admission = Admission::Verified;
        entries.pop();
        assert!(
            require_official_maps(&entries)
                .unwrap_err()
                .to_string()
                .contains("found 61")
        );
    }
}

#[cfg(local_validation)]
fn preflight_catalog(world: &mut World, root: &Path) {
    let paths: Vec<_> = world
        .resource::<MapSelection>()
        .maps
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    for (index, path) in paths.iter().enumerate() {
        let admission = match validate_request(world, root, path) {
            Ok(()) => Admission::Verified,
            Err(error) => {
                eprintln!("Map unavailable: {path}: {error}");
                Admission::Rejected(error.to_string())
            }
        };
        world.resource_mut::<MapSelection>().maps[index].admission = admission;
    }
}

pub(super) fn reload(world: &mut World) {
    if world.get_resource::<MapSelection>().is_some_and(|maps| {
        matches!(
            maps.catalog_state,
            crate::content::map_selection::CatalogState::RefreshRequested
        ) && maps.open
    }) && let Err(error) = refresh(world)
    {
        let mut maps = world.resource_mut::<MapSelection>();
        maps.catalog_state = crate::content::map_selection::CatalogState::Ready;
        let current = maps.current;
        maps.reject(current, error.to_string());
        maps.open = false;
        if let Some(mut menu) = world.get_resource_mut::<playtest_ui::Menu>() {
            menu.map_unavailable();
        }
        eprintln!("Unable to refresh original map chooser: {error}");
    }
    let Some(index) = world
        .get_resource::<MapSelection>()
        .and_then(|maps| maps.requested)
    else {
        return;
    };
    if let Err(error) = super::saved_match::finish_before_transition(world) {
        world.resource_mut::<crate::persistence::Status>().error = Some(error);
        world.resource_mut::<MapSelection>().requested = None;
        return;
    }
    let root = world.resource::<Location>().0.clone();
    let path = world.resource::<MapSelection>().maps[index].path.clone();
    if world.resource::<MapSelection>().maps[index]
        .admission
        .rejection()
        .is_some()
    {
        world.resource_mut::<MapSelection>().requested = None;
        return;
    }
    let generation = world.resource::<Match>().generation.wrapping_add(1);
    let seed = world.resource::<Match>().simulation.random_seed();
    let name = world.resource::<UiData>().preferences.name.clone();
    let settings = match validate_request(world, &root, &path).and_then(|()| {
        load_map_configured(world, &root, &LoadConfiguration::normal(&[]), &path, false)
    }) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("Unable to load selected original map {path}: {error}");
            let mut maps = world.resource_mut::<MapSelection>();
            maps.reject(index, error.to_string());
            maps.open = false;
            if let Some(mut menu) = world.get_resource_mut::<playtest_ui::Menu>() {
                menu.map_unavailable();
            }
            return;
        }
    };
    // Keep the current window and engine entities; retire only game-owned scene,
    // UI and sound roots. ChildOf linked despawn retires their complete trees.
    crate::source_audio::retire_map_players(world);
    clear_scene(world);
    let mut menu = world
        .remove_resource::<playtest_ui::Menu>()
        .expect("loaded skirmish menu");
    let capacity = {
        let mut battle = world.resource_mut::<Match>();
        battle.generation = generation;
        battle.simulation.set_random_seed(seed);
        battle.simulation.slots.len()
    };
    menu.apply_map(capacity);
    world.resource_mut::<UiData>().preferences.name = name;
    let title = world.resource::<MapSelection>().maps[index].title.clone();
    world.resource_mut::<UiData>().map_title = title;
    world.insert_resource(CameraRig {
        motion: crate::playtest::CameraMotion::default(),
        focus: Vec2::ZERO,
        distance: settings.max_height,
        generation: u32::MAX,
        settings,
    });
    let result = setup_scene(world);
    world.insert_resource(menu);
    if let Err(error) = result {
        // Setup systems only register prepared resources. A schedule failure is
        // an engine error, not a successful map selection or a partial fallback.
        error!("Selected-map presentation setup failed: {error}");
        world.write_message(AppExit::error());
        return;
    }
    world.resource_mut::<MapSelection>().commit(index);
    eprintln!(
        "Selected original map loaded: {path}; {capacity} player slots; generation {generation}"
    );
}

pub(super) fn refresh(world: &mut World) -> Result<(), Box<dyn Error>> {
    let root = world.resource::<Location>().0.clone();
    let assets = crate::content::content_overlay::assets(
        &root,
        world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )?;
    world.resource_scope(|world, mut maps: Mut<MapSelection>| {
        maps.refresh(&assets, &mut world.resource_mut::<UiData>())?;
        if world.contains_resource::<Assets<Image>>() {
            let textures = std::mem::take(&mut world.resource_mut::<UiData>().textures);
            for (name, texture) in textures {
                let handle = world.resource_mut::<Assets<Image>>().add(texture);
                world.resource_mut::<UiData>().handles.insert(name, handle);
            }
        }
        Ok(())
    })
}

pub(super) fn validate_request(
    world: &World,
    root: &Path,
    path: &str,
) -> Result<(), Box<dyn Error>> {
    let assets = crate::content::content_overlay::assets(
        root,
        world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )?;
    let settings = world_data::camera_settings(&assets, root)?;
    let definitions = world_data::object_definitions(&assets)?;
    candidate_preflight(world, root, &assets, path, &settings, &definitions)
}

pub(super) fn clear_scene(world: &mut World) {
    clear_scene_except(world, &[]);
}
pub(super) fn clear_scene_except(world: &mut World, keep: &[Entity]) {
    crate::render::source_material::mappers::retire(world);
    let roots: Vec<_> = world
        .query_filtered::<Entity, (
            Without<ChildOf>,
            Without<crate::source_audio::RetiringMusic>,
            Or<(With<Transform>, With<Node>, With<AudioPlayer>)>,
        )>()
        .iter(world)
        .collect();
    for entity in roots {
        if !keep.contains(&entity) {
            world.despawn(entity);
        }
    }
}

pub(super) fn setup_scene(world: &mut World) -> Result<(), bevy::ecs::system::RunSystemError> {
    world.run_system_once(playtest_view::setup)?;
    world.run_system_once(playtest_ui::setup)?;
    world.run_system_once(crate::input::setup)?;
    world.run_system_once(crate::hud::waypoint_display::setup)?;
    world.run_system_once(crate::hud::move_hint::setup)?;
    world.run_system_once(crate::hud::attack_cursor::setup)?;
    world.run_system_once(crate::hud::radius_cursor::setup)?;
    world.run_system_once(crate::hud::radar::setup)?;
    world.run_system_once(crate::hud::notifications::setup)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_admission_checks_the_same_mesh_material_support_as_runtime.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_startup_checks_only_current_and_missing_request_preserves_loaded_world.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_frontline_load_retains_original_valve_station.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_custom_reload_revalidates_changed_local_data_and_preserves_loaded_resources.rs"
    ));

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps/installed_map_retirement_keeps_original_loading_music_until_its_fade_finishes.rs"
    ));

    #[test]
    fn map_retirement_removes_scene_children_and_keeps_window_and_engine_state() {
        let mut world = World::new();
        let window = world
            .spawn((Window::default(), bevy::window::PrimaryWindow))
            .id();
        let engine = world.spawn_empty().id();
        let scene = world.spawn(Transform::default()).id();
        let child = world.spawn((Transform::default(), ChildOf(scene))).id();
        let ui = world.spawn(Node::default()).id();
        let sound = world
            .spawn(AudioPlayer::<AudioSource>(Handle::default()))
            .id();
        clear_scene(&mut world);
        for entity in [scene, child, ui, sound] {
            assert!(world.get_entity(entity).is_err());
        }
        assert!(world.get_entity(window).is_ok());
        assert!(world.get_entity(engine).is_ok());
    }
}

#[cfg(all(test, unix, local_validation))]
mod reopen_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/maps_reopen_tests.rs"
    ));
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest/maps_validation.rs"
));
