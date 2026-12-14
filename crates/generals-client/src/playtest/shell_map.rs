//! `Shell::showShellMap` runs the authored `GAME_SHELL` world behind the menus.
//! It shares ordinary model, effect and simulation consumers; only startup,
//! input/HUD admission and the source scripted camera differ from skirmish.
mod camera;
use super::{CameraRig, LoadConfiguration, Match, maps, startup};
use crate::{
    content::world_data::{CameraSettings, RENDER_TO_SOURCE, SOURCE_TO_RENDER},
    control_bar::UiData,
    playtest_ui,
    world::terrain::Terrain,
};
use bevy::{ecs::system::RunSystemOnce, prelude::*, window::PrimaryWindow};
use generals_assets::{content, map::MapValue, virtual_assets::VirtualAssets};
use generals_sim::skirmish::map_scripts::Presentation;
use std::{error::Error, path::PathBuf, thread::JoinHandle};

type SceneTask = JoinHandle<Result<(World, CameraSettings, View), String>>;

#[derive(Resource)]
pub(super) struct Runtime {
    root: PathBuf,
    path: Option<String>,
    requested: bool,
    task: Option<SceneTask>,
    menu: MenuState,
}
#[derive(Default)]
struct MenuState {
    options: bool,
    skirmish: bool,
    entered: bool,
}

impl MenuState {
    fn hooks(&mut self, options: bool, skirmish: bool, frame: u32) -> Vec<&'static str> {
        let mut hooks = Vec::new();
        if self.options != options {
            hooks.push(if options {
                "ShellOptionsOpened"
            } else {
                "ShellOptionsClosed"
            });
        }
        if self.skirmish != skirmish {
            hooks.push(if skirmish {
                "ShellSkirmishOpened"
            } else {
                "ShellSkirmishClosed"
            });
        }
        // SkirmishGameOptionsMenuUpdate observes the fresh shell logic frame.
        if skirmish && frame == 1 && !self.entered {
            hooks.push("ShellSkirmishEnteredFromGame");
            self.entered = true;
        }
        self.options = options;
        self.skirmish = skirmish;
        hooks
    }
}

#[derive(Resource)]
struct View {
    position: Vec3,
    yaw: f32,
    pitch: f32,
    offset_z: f32,
    zoom: f32,
    movement: Option<camera::Movement>,
}

pub(super) fn prepare(
    assets: &VirtualAssets,
    root: &std::path::Path,
) -> Result<Runtime, Box<dyn Error>> {
    let file = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let global = crate::skirmish_data::definition(std::slice::from_ref(&file), "GameData", "")?;
    let enabled = crate::skirmish_data::field(&global.lines, 0, "ShellMapOn")
        .map(crate::skirmish_data::scalar)
        .transpose()?
        .map_or(Ok(true), |value| match value {
            value if value.eq_ignore_ascii_case("Yes") => Ok(true),
            value if value.eq_ignore_ascii_case("No") => Ok(false),
            _ => Err("Invalid ShellMapOn"),
        })?;
    let path = crate::skirmish_data::field(&global.lines, 0, "ShellMapName")
        .map(crate::skirmish_data::scalar)
        .transpose()?
        .unwrap_or("Maps\\ShellMap1\\ShellMap1.map");
    Ok(Runtime {
        root: root.to_owned(),
        path: (enabled && !std::env::args().any(|arg| arg.eq_ignore_ascii_case("-noshellmap")))
            .then(|| path.to_owned()),
        requested: true,
        task: None,
        menu: MenuState::default(),
    })
}

pub(super) fn configure(app: &mut App) {
    app.add_systems(
        PreUpdate,
        update
            .before(startup::update)
            .run_if(resource_exists::<Runtime>),
    );
    app.add_systems(
        Update,
        update_camera
            .after(super::update_camera)
            .before(crate::playtest_view::sync_pass_cameras)
            .run_if(active),
    );
}
fn active(battle: Option<Res<Match>>) -> bool {
    battle.is_some_and(|battle| battle.simulation.is_shell())
}

fn update(world: &mut World) {
    update_menu_hooks(world);
    if world
        .get_resource::<Match>()
        .is_some_and(|battle| !battle.simulation.is_shell() && !battle.started)
        && let Err(error) = return_to_shell(world)
    {
        error!("Original shell transition: {error}");
        world.write_message(AppExit::error());
    }
    if !startup::shell_active(world) || world.resource::<startup::Shell>().loading() {
        return;
    }
    if world
        .resource::<Runtime>()
        .task
        .as_ref()
        .is_some_and(JoinHandle::is_finished)
    {
        let result = world
            .resource_mut::<Runtime>()
            .task
            .take()
            .expect("completed shell worker")
            .join();
        match result {
            Ok(Ok((prepared, settings, view))) => {
                if let Err(error) = commit(world, prepared, settings, view) {
                    error!("Original shell presentation: {error}");
                    world.write_message(AppExit::error());
                }
            }
            Ok(Err(error)) => {
                error!("Original shell map: {error}");
                world.write_message(AppExit::error());
            }
            Err(_) => {
                error!("Original shell map loader panicked");
                world.write_message(AppExit::error());
            }
        }
    }
    if !std::mem::take(&mut world.resource_mut::<Runtime>().requested) {
        return;
    }
    let Some(path) = world.resource::<Runtime>().path.clone() else {
        return;
    };
    let root = world.resource::<Runtime>().root.clone();
    let preferences = world
        .resource::<crate::settings::options_preferences::Preferences>()
        .clone();
    let overlay = world
        .get_resource::<crate::content::content_overlay::ContentOverlay>()
        .cloned();
    world.resource_mut::<Runtime>().task = Some(std::thread::spawn(move || {
        let mut prepared = World::new();
        prepared.insert_resource(preferences);
        if let Some(overlay) = overlay {
            prepared.insert_resource(overlay);
        }
        let config = LoadConfiguration {
            shell: true,
            opponent: false,
            start_match: false,
            factions: &[],
            #[cfg(local_validation)]
            capture: &super::ScreenCapture::None,
        };
        let settings = super::load_map_configured(&mut prepared, &root, &config, &path, false)
            .map_err(|error| error.to_string())?;
        let view =
            View::load(&prepared, &root, &path, &settings).map_err(|error| error.to_string())?;
        Ok((prepared, settings, view))
    }));
}

fn update_menu_hooks(world: &mut World) {
    let Some(battle) = world
        .get_resource::<Match>()
        .filter(|battle| battle.simulation.is_shell())
    else {
        return;
    };
    let frame = battle.simulation.update_frame();
    let menu = world.resource::<playtest_ui::Menu>();
    let (options, skirmish) = (menu.options_open, menu.skirmish_setup());
    let hooks = world
        .resource_mut::<Runtime>()
        .menu
        .hooks(options, skirmish, frame);
    for hook in hooks {
        world
            .resource_mut::<Match>()
            .simulation
            .signal_ui_interaction(hook);
    }
}

fn show_system_cursor(world: &mut World) {
    for mut cursor in world
        .query::<&mut bevy::window::CursorOptions>()
        .iter_mut(world)
    {
        cursor.visible = true;
    }
}

fn return_to_shell(world: &mut World) -> Result<(), String> {
    crate::persistence::finish_for_transition(&mut world.resource_mut::<Match>())?;
    crate::source_audio::retire_map_players(world);
    maps::clear_scene(world);
    show_system_cursor(world);
    world.remove_resource::<Match>();
    world.remove_resource::<CameraRig>();
    world.remove_resource::<View>();
    let root = world.resource::<Runtime>().root.clone();
    let assets = crate::content::content_overlay::assets(
        &root,
        world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )
    .map_err(|error| error.to_string())?;
    let mut audio = crate::source_audio::load_shell(&assets, &root.join("UserData/Options.ini"))
        .map_err(|error| error.to_string())?;
    let values = world
        .resource::<crate::settings::options_preferences::Preferences>()
        .applied();
    audio.apply_volumes(values.music, values.sound, values.sound3d, values.voice);
    audio.apply_money_transaction_volume(values.money_transaction_volume);
    world.insert_resource(audio);
    world
        .run_system_once(playtest_ui::shell::setup)
        .map_err(|error| error.to_string())?;
    let mut runtime = world.resource_mut::<Runtime>();
    runtime.requested = runtime.task.is_none();
    Ok(())
}

fn commit(
    world: &mut World,
    mut prepared: World,
    mut settings: CameraSettings,
    view: View,
) -> Result<(), String> {
    let menu = world
        .remove_resource::<playtest_ui::Menu>()
        .ok_or("Shell menu is missing")?;
    // Metadata selection may have changed while the original shell map loaded.
    let old = world.resource::<UiData>();
    let mut data = prepared.resource_mut::<UiData>();
    data.map_title.clone_from(&old.map_title);
    data.map_preview.clone_from(&old.map_preview);
    data.map_starts.clone_from(&old.map_starts);
    data.map_extent = old.map_extent;
    if let Some(maps) = world.get_resource::<crate::content::map_selection::MapSelection>() {
        for entry in &maps.maps {
            if let Some(handle) = old.handles.get(&entry.preview) {
                data.handles.insert(entry.preview.clone(), handle.clone());
            }
        }
    }
    let keep = world
        .resource_mut::<crate::source_audio::SourceAudio>()
        .carry_shell_music(&mut prepared.resource_mut::<crate::source_audio::SourceAudio>());
    crate::source_audio::retire_except(world, &keep);
    maps::clear_scene_except(world, &keep);
    startup::install_resources(world, &mut prepared);
    show_system_cursor(world);
    settings.viewport_height = 1.0; // GAME_SHELL hides the control bar.
    let generation = world.resource::<Match>().generation;
    world.insert_resource(CameraRig {
        focus: view.position.truncate() * SOURCE_TO_RENDER,
        distance: settings.max_height,
        generation,
        settings,
        motion: super::camera_motion::State::default(),
    });
    world.insert_resource(view);
    world.insert_resource(crate::world::shell_presentation::Settings::default());
    world
        .run_system_once(crate::playtest_view::setup)
        .map_err(|error| error.to_string())?;
    world
        .run_system_once(crate::input::setup)
        .map_err(|error| error.to_string())?;
    world.resource_mut::<Runtime>().menu = MenuState {
        skirmish: menu.skirmish_setup(),
        ..Default::default()
    };
    world.insert_resource(menu);
    startup::rebuild_shell(world);
    eprintln!("Original shell map committed: normal_scene=true seed=0");
    Ok(())
}

pub(super) fn initial_position(objects: &[generals_assets::map::MapObject]) -> Vec3 {
    objects.iter().rev().find(|object| matches!(object.properties.get("waypointName"), Some(MapValue::Ascii(name)) if name == "InitialCameraPosition"))
        .map_or(Vec3::new(50.0, 50.0, 0.0), |object| Vec3::from_array(object.position))
}

#[cfg(all(test, local_validation))]
pub fn installed_world() -> World {
    let root = generals_assets::game_root().unwrap();
    let mut world = World::new();
    let config = LoadConfiguration {
        shell: true,
        opponent: false,
        start_match: false,
        factions: &[],
        capture: &super::ScreenCapture::None,
    };
    super::load_map_configured(
        &mut world,
        &root,
        &config,
        "Maps\\ShellMapMD\\ShellMapMD.map",
        false,
    )
    .unwrap();
    world
}

#[cfg(all(test, local_validation))]
pub fn installed_match() -> Match {
    installed_world().remove_resource::<Match>().unwrap()
}

impl View {
    fn load(
        world: &World,
        root: &std::path::Path,
        path: &str,
        settings: &CameraSettings,
    ) -> Result<Self, Box<dyn Error>> {
        let assets = crate::content::content_overlay::assets(
            root,
            world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
        )?;
        let map = generals_assets::map::MapData::parse(&assets.read(path)?.bytes)?;
        let local = crate::content::world_data::map_content(&assets, path)?;
        let assets = assets.with_map_ini_provenance(local.effective_files, local.raw_sources)?;
        // GameLogic::loadMap uses this waypoint, with literal (50,50,0) fallback.
        let mut position = initial_position(&map.objects);
        let terrain = world.resource::<Terrain>();
        position.z =
            (terrain.sample(position.truncate() * SOURCE_TO_RENDER) * RENDER_TO_SOURCE).min(120.0);
        let file = content::scan(assets.read("data/ini/gamedata.ini")?)?;
        let global = crate::skirmish_data::definition(std::slice::from_ref(&file), "GameData", "")?;
        let reference_height = crate::skirmish_data::field(&global.lines, 0, "CameraHeight")
            .map(crate::skirmish_data::scalar)
            .transpose()?
            .map_or(Ok(0.0), str::parse::<f32>)?;
        let offset_z = position.z + reference_height;
        if !offset_z.is_finite() || offset_z <= 0.0 {
            return Err("Invalid original scripted camera height".into());
        }
        let height = settings.max_height * RENDER_TO_SOURCE;
        let zoom = (maximum_ground(terrain, position.truncate()) + height) / offset_z;
        Ok(Self {
            position,
            yaw: settings.yaw,
            pitch: settings.pitch,
            offset_z,
            zoom,
            movement: None,
        })
    }
    fn action(&mut self, action: &Presentation, terrain: &Terrain) {
        match action {
            Presentation::CameraMove {
                destination,
                milliseconds,
                shutter: _,
                ease_in,
                ease_out,
            } => {
                let destination = Vec3::from_array(*destination);
                let ground =
                    terrain.sample(destination.truncate() * SOURCE_TO_RENDER) * RENDER_TO_SOURCE;
                self.movement = Some(camera::Movement::new(
                    self.position,
                    self.yaw,
                    destination,
                    ground,
                    *milliseconds,
                    [*ease_in, *ease_out],
                ));
                if *milliseconds <= 1 {
                    self.advance(1.0);
                }
            }
            Presentation::CameraLookToward(target) => {
                if let Some(movement) = &mut self.movement {
                    movement.look_toward(Vec3::from_array(*target));
                }
            }
            // Every non-camera action is consumed by shell_presentation::apply.
            _ => {}
        }
    }
    fn advance(&mut self, milliseconds: f32) {
        if let Some(movement) = &mut self.movement
            && movement.advance(milliseconds, &mut self.position, &mut self.yaw)
        {
            self.movement = None;
        }
    }
    fn pose(&self, shake: Vec2) -> (Vec3, Vec3) {
        let z = self.offset_z * self.zoom;
        let y = -(z / 37.5_f32.to_radians().tan());
        let (sine, cosine) = (self.pitch - 37.5_f32.to_radians()).sin_cos();
        // Preserve separate native rotation products before summation.
        let cosine_y = y * cosine;
        let sine_z = z * sine;
        let sine_y = -y * sine;
        let cosine_z = z * cosine;
        let pitched_y = cosine_y + sine_z;
        let pitched_z = sine_y + cosine_z;
        let scale = 1.0 - self.position.z / z;
        let (sine, cosine) = self.yaw.sin_cos();
        let offset =
            Vec3::new(-pitched_y * sine, pitched_z, -pitched_y * cosine) * scale * SOURCE_TO_RENDER;
        let target =
            Vec3::new(self.position.x, self.position.z, -self.position.y) * SOURCE_TO_RENDER;
        let target = Vec3::new(target.x + shake.x, target.y, target.z - shake.y);
        (target + offset, target)
    }
}
// PRESERVE_RETAIL_SCRIPTED_CAMERA keeps max-of-five for non-user cameras;
// the ordinary user camera takes the separate smooth average branch.
fn maximum_ground(terrain: &Terrain, position: Vec2) -> f32 {
    let point = position * SOURCE_TO_RENDER;
    [
        Vec2::ZERO,
        Vec2::new(4.0, -4.0),
        Vec2::new(-4.0, -4.0),
        Vec2::new(4.0, 4.0),
        Vec2::new(-4.0, 4.0),
    ]
    .into_iter()
    .map(|delta| terrain.sample(point + delta))
    .fold(f32::NEG_INFINITY, f32::max)
        * RENDER_TO_SOURCE
}
#[derive(bevy::ecs::system::SystemParam)]
struct SceneResources<'w> {
    terrain: Res<'w, Terrain>,
    time: Res<'w, Time<Virtual>>,
    particles: Res<'w, crate::effects::particles::Particles>,
    audio: ResMut<'w, crate::source_audio::SourceAudio>,
    presentation: ResMut<'w, crate::world::shell_presentation::Settings>,
}
fn update_camera(
    mut battle: ResMut<Match>,
    mut view: ResMut<View>,
    resources: SceneResources,
    mut rig: ResMut<CameraRig>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<
        (&mut Transform, &mut Projection, &mut Camera),
        With<crate::playtest_view::WorldCamera>,
    >,
) {
    let SceneResources {
        terrain,
        time,
        particles,
        mut audio,
        mut presentation,
    } = resources;
    let terrain = terrain.into_inner();
    let time = time.into_inner();
    let particles = particles.into_inner();
    let window = window.into_inner();
    for action in battle.simulation.take_map_script_presentation() {
        crate::world::shell_presentation::apply(&action, &mut presentation, &mut audio);
        view.action(&action, terrain);
    }
    if !battle.paused {
        view.advance(time.delta_secs() * 1000.0);
    }
    let (eye, target) = view.pose(particles.camera_shake());
    rig.focus = view.position.truncate() * SOURCE_TO_RENDER;
    rig.settings.yaw = view.yaw;
    let (mut transform, mut projection, mut camera) = camera.into_inner();
    camera.viewport = Some(bevy::camera::Viewport {
        physical_position: UVec2::ZERO,
        physical_size: window.physical_size(),
        depth: 0.0..1.0,
    });
    if let Projection::Perspective(projection) = &mut *projection {
        projection.fov =
            2.0 * ((50_f32.to_radians() * 0.5).tan() / (window.width() / window.height())).atan();
        projection.near = 1.0;
        projection.far =
            super::camera_terrain::clip_far(terrain, eye, target, rig.settings.draw_entire_terrain);
    }
    transform.set_if_neq(Transform::from_translation(eye).looking_at(target, Vec3::Y));
    audio.set_listener(target, eye);
}

#[cfg(all(test, local_validation))]
mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/shell_map/tests.rs"
    ));
}

#[cfg(test)]
mod hook_tests {
    use super::MenuState;

    #[test]
    fn shell_menu_transitions_and_first_logic_frame_emit_native_hooks_once() {
        let mut menu = MenuState::default();
        assert!(menu.hooks(false, false, 0).is_empty());
        assert_eq!(menu.hooks(true, false, 0), ["ShellOptionsOpened"]);
        assert!(menu.hooks(true, false, 0).is_empty());
        assert_eq!(
            menu.hooks(false, true, 0),
            ["ShellOptionsClosed", "ShellSkirmishOpened"]
        );
        assert_eq!(menu.hooks(false, true, 1), ["ShellSkirmishEnteredFromGame"]);
        assert!(menu.hooks(false, true, 1).is_empty());
        assert_eq!(menu.hooks(false, false, 2), ["ShellSkirmishClosed"]);
        assert_eq!(menu.hooks(false, true, 3), ["ShellSkirmishOpened"]);
    }
}
