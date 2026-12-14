//! Shell.cpp keeps the original menu independent of a `GAME_SHELL` or skirmish world.
use super::{CameraRig, LoadConfiguration, Match, load_map_configured, maps};
use crate::{
    content::map_selection::MapSelection, content::world_data::CameraSettings, control_bar::UiData,
    playtest_ui,
};
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use std::{
    error::Error,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Resource)]
pub(super) struct Progress {
    pub(super) completed: Arc<AtomicUsize>,
    pub(super) cancelled: Arc<AtomicBool>,
}

pub struct Configuration {
    pub(crate) slots: Vec<generals_sim::skirmish::PlayerSlot>,
    pub(crate) faction_choices: Vec<generals_sim::skirmish::Faction>,
    pub(crate) seed: u32,
    pub(crate) starting_cash: u32,
    pub(crate) superweapon_restriction: u32,
    pub(crate) game_speed: u8,
}

impl Configuration {
    pub(crate) fn start(self, battle: &mut Match) -> Result<(), Box<dyn Error>> {
        crate::persistence::finish_for_transition(battle)?;
        battle
            .simulation
            .configure_faction_choices(self.faction_choices)?;
        battle.simulation.set_random_seed(self.seed);
        battle
            .simulation
            .set_match_options(self.starting_cash, self.superweapon_restriction);
        battle.game_speed = self.game_speed;
        battle.simulation.reset_slots(self.slots)?;
        battle.begin();
        Ok(())
    }
}

#[derive(Resource)]
pub struct Shell {
    root: PathBuf,
    path: String,
    setup_requested: bool,
    start_requested: bool,
    seed: u32,
    progress: Arc<AtomicUsize>,
    cancelled: Arc<AtomicBool>,
    task: Option<JoinHandle<Result<(World, CameraSettings), String>>>,
    started: Option<Instant>,
    startup_at: Instant,
    loading_slots: Option<generals_sim::skirmish::ResolvedSlots>,
}

impl Shell {
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn open_setup(&mut self) {
        self.setup_requested = true;
        // SkirmishGameOptionsMenu initializes its seed from a 32-bit clock.
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .to_le_bytes();
        self.seed = u32::from_le_bytes(millis[..4].try_into().expect("four seed bytes"));
    }

    pub(crate) const fn start(&mut self) {
        if self.task.is_none() {
            self.start_requested = true;
        }
    }

    pub(crate) fn cancel(&mut self) {
        self.start_requested = false;
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub(crate) const fn loading_slots(&self) -> Option<&generals_sim::skirmish::ResolvedSlots> {
        self.loading_slots.as_ref()
    }

    pub(crate) const fn loading(&self) -> bool {
        self.start_requested || self.task.is_some()
    }

    pub(crate) fn completed(&self) -> usize {
        self.progress.load(Ordering::Relaxed)
    }

    pub(crate) fn startup_elapsed_ms(&self) -> f64 {
        self.startup_at.elapsed().as_secs_f64() * 1000.0
    }

    pub(crate) const fn seed(&self) -> u32 {
        self.seed
    }
}

pub(super) fn phase_reporter<'a>(
    world: &World,
    map_name: &'a str,
) -> impl Fn(&str) -> Result<(), Box<dyn Error>> + use<'a> {
    let started = Instant::now();
    let progress = world
        .get_resource::<Progress>()
        .map(|progress| (progress.completed.clone(), progress.cancelled.clone()));
    move |phase| {
        if let Some((progress, cancelled)) = &progress {
            if cancelled.load(Ordering::Relaxed) {
                return Err("Map loading cancelled".into());
            }
            progress.store(completed_phase(phase), Ordering::Relaxed);
        }
        eprintln!(
            "Map load: path={map_name} phase={phase} elapsed_ms={:.3}",
            started.elapsed().as_secs_f64() * 1000.0
        );
        Ok(())
    }
}

pub(super) fn completed_phase(phase: &str) -> usize {
    // GameLogic.cpp LOAD_PROGRESS_POST_LOAD_MAP=2 and MAX_ALL_THE_FREAKN_OBJECTS=80.
    // Rust loads shared assets before constructing the world; hold the last reached
    // source milestone until its actual map objects are ready.
    if phase == "complete" { 80 } else { 2 }
}

fn window_closing(
    mut events: MessageReader<bevy::window::WindowCloseRequested>,
    windows: Query<(), With<bevy::window::PrimaryWindow>>,
    mut shell: ResMut<Shell>,
) {
    if events.read().any(|event| windows.contains(event.window)) {
        shell.cancel();
    }
}

pub fn shell_active(world: &World) -> bool {
    world
        .get_resource::<Match>()
        .is_none_or(|battle| battle.simulation.is_shell())
}

pub(super) fn playable(world: &World) -> bool {
    world
        .get_resource::<Match>()
        .is_some_and(|battle| !battle.simulation.is_shell())
}

pub fn interactive(world: &World) -> bool {
    shell_active(world)
        && world
            .get_resource::<Shell>()
            .is_none_or(|shell| !shell.loading())
}

fn prepare(
    mut app: App,
    root: &Path,
    diagnostic: bool,
    map_path: &str,
    started: Instant,
) -> Result<App, Box<dyn Error>> {
    let assets = crate::content::content_overlay::assets(
        root,
        app.world()
            .get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )?;
    app.insert_resource(super::shell_map::prepare(&assets, root)?);
    let options = root.join("UserData/Options.ini");
    let preferences = crate::settings::options_preferences::Preferences::load(&assets, &options)?;
    let presets = crate::settings::graphics_settings::Presets::load(&assets)?;
    app.insert_resource(presets.current(&preferences, None))
        .insert_resource(presets);
    let mut audio = crate::source_audio::load_shell(&assets, &options)?;
    let values = preferences.applied();
    audio.apply_volumes(values.music, values.sound, values.sound3d, values.voice);
    audio.apply_money_transaction_volume(values.money_transaction_volume);
    let data = crate::control_bar::load_shell(&assets, &options)?;
    app.insert_resource(data)
        .insert_resource(preferences)
        .insert_resource(audio)
        .insert_resource(Shell {
            root: root.to_owned(),
            path: map_path.to_owned(),
            setup_requested: false,
            start_requested: false,
            seed: 0,
            progress: Arc::new(AtomicUsize::new(0)),
            cancelled: Arc::new(AtomicBool::new(false)),
            task: None,
            started: None,
            startup_at: started,
            loading_slots: None,
        });
    if let Some(interval) = crate::input::system_double_click_interval() {
        app.insert_resource(crate::content::map_selection::DoubleClickInterval(interval));
    }
    eprintln!(
        "Startup shell assets ready: elapsed_ms={:.3}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    super::initialize_app(&mut app, false, diagnostic);
    super::configure_app(&mut app);
    app.add_systems(First, (window_created, window_closing));
    super::configure_frame_pacing(&mut app);
    crate::playtest_view::register_capture(&mut app, false, root.join("output/playtest.png"));
    Ok(app)
}

pub(super) fn run(
    app: App,
    root: &Path,
    map_path: &str,
    started: Instant,
) -> Result<(), Box<dyn Error>> {
    let mut app = prepare(app, root, false, map_path, started)?;
    eprintln!(
        "Startup shell event loop ready: elapsed_ms={:.3}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    if app.run().is_error() {
        return Err("Game exited with an error; see the launch log.".into());
    }
    Ok(())
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest/startup_validation.rs"
));

fn window_created(
    mut events: MessageReader<bevy::window::WindowCreated>,
    windows: Query<(), With<bevy::window::PrimaryWindow>>,
    shell: Res<Shell>,
    mut reported: Local<bool>,
) {
    let shell = shell.into_inner();
    for event in events.read() {
        if !*reported && windows.contains(event.window) {
            *reported = true;
            eprintln!(
                "Startup native window created: elapsed_ms={:.3}",
                shell.startup_elapsed_ms()
            );
        }
    }
}

pub(super) fn update(world: &mut World) {
    if !shell_active(world) {
        return;
    }
    if world
        .resource::<Shell>()
        .task
        .as_ref()
        .is_some_and(JoinHandle::is_finished)
    {
        let task = world
            .resource_mut::<Shell>()
            .task
            .take()
            .expect("completed map task");
        let result = task.join();
        if world.resource::<Shell>().cancelled.load(Ordering::Relaxed) {
            // Keep the sole worker until it has stopped; cancelled results never commit.
            world.resource_mut::<Shell>().started = None;
            world.resource_mut::<Shell>().loading_slots = None;
            world
                .resource_mut::<crate::source_audio::SourceAudio>()
                .end_load_screen();
            return;
        }
        match result {
            Ok(Ok((prepared, settings))) => commit(world, prepared, settings),
            Ok(Err(reason)) => reject(world, &reason),
            Err(_) => reject(world, "Map loading worker panicked; see the launch log"),
        }
        return;
    }
    if world.resource::<Shell>().loading() && !world.resource::<Shell>().start_requested {
        return;
    }
    if std::mem::take(&mut world.resource_mut::<Shell>().setup_requested)
        && let Err(error) = open_setup(world)
    {
        reject(world, &error.to_string());
    }
    if world.get_resource::<MapSelection>().is_some_and(|maps| {
        maps.open
            && matches!(
                maps.catalog_state,
                crate::content::map_selection::CatalogState::RefreshRequested
            )
    }) {
        if let Err(error) = maps::refresh(world) {
            world.resource_mut::<MapSelection>().catalog_state =
                crate::content::map_selection::CatalogState::Ready;
            reject(world, &error.to_string());
        } else {
            let maps = world.resource::<MapSelection>();
            let map = &maps.maps[maps.current];
            let data = world.resource::<UiData>();
            if data.map_title != map.title
                || data.map_preview != map.preview
                || data.map_extent != map.extent
                || data.map_starts != map.starts
            {
                let current = maps.current;
                select_metadata(world, current, false);
                world.resource_mut::<MapSelection>().open = true;
                rebuild_shell(world);
            }
        }
    }
    if let Some(index) = world
        .get_resource::<MapSelection>()
        .and_then(|maps| maps.requested)
    {
        select_metadata(world, index, false);
        rebuild_shell(world);
    }
    if std::mem::take(&mut world.resource_mut::<Shell>().start_requested) {
        start_loading(world);
    }
}

fn open_setup(world: &mut World) -> Result<(), Box<dyn Error>> {
    if !world.contains_resource::<MapSelection>() {
        let shell = world.resource::<Shell>();
        let root = shell.root.clone();
        let path = shell.path.clone();
        let assets = crate::content::content_overlay::assets(
            &root,
            world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
        )?;
        let maps = crate::content::map_selection::load_shell(
            &assets,
            &mut world.resource_mut::<UiData>(),
            &path,
        )?;
        let current = maps.current;
        world.insert_resource(maps);
        world.insert_resource(maps::Location(root));
        select_metadata(world, current, true);
        rebuild_shell(world);
    }
    playtest_ui::shell::enter_setup(world);
    Ok(())
}

fn select_metadata(world: &mut World, index: usize, initial: bool) {
    world.resource_scope(|world, mut maps: Mut<MapSelection>| {
        let map = &maps.maps[index];
        let mut data = world.resource_mut::<UiData>();
        data.map_title.clone_from(&map.title);
        data.map_preview.clone_from(&map.preview);
        data.map_extent = map.extent;
        data.map_starts.clone_from(&map.starts);
        let capacity = map.capacity;
        // Choosing metadata does not admit its gameplay. Only a successful strict load does.
        maps.current = index;
        maps.requested = None;
        maps.open = false;
        playtest_ui::shell::map_capacity(world, capacity, initial);
    });
}

pub(super) fn rebuild_shell(world: &mut World) {
    let menu = world
        .remove_resource::<playtest_ui::Menu>()
        .expect("shell menu");
    // The background map can finish loading while Options is open. Rebuild
    // its widgets without starting a new edit or losing a resolution preview.
    let options = menu.options_open.then(|| {
        world
            .remove_resource::<playtest_ui::options::Editor>()
            .expect("open Options editor")
    });
    let roots: Vec<_> = world
        .query_filtered::<Entity, (Without<ChildOf>, Or<(With<Node>, With<Camera2d>)>)>()
        .iter(world)
        .collect();
    for entity in roots {
        world.despawn(entity);
    }
    let result = world.run_system_once(playtest_ui::shell::setup);
    world.insert_resource(menu);
    if let Some(mut editor) = options {
        editor.invalidate_graphics_controls();
        world.insert_resource(editor);
    }
    if let Err(error) = result {
        error!("Shell presentation setup failed: {error}");
        world.write_message(AppExit::error());
    }
}

fn start_loading(world: &mut World) {
    let maps = world.resource::<MapSelection>();
    let map = &maps.maps[maps.current];
    if map.admission.rejection().is_some() {
        return;
    }
    let path = map.path.clone();
    let configuration = world.resource::<playtest_ui::Menu>().configuration(
        world.resource::<Shell>().seed,
        world.resource::<UiData>().random_factions.clone(),
    );
    if let Err(error) = prepare_loading_screen(world, &configuration) {
        reject(world, &error.to_string());
        return;
    }
    let preferences = world
        .resource::<crate::settings::options_preferences::Preferences>()
        .clone();
    let overlay = world
        .get_resource::<crate::content::content_overlay::ContentOverlay>()
        .cloned();
    let shell = world.resource::<Shell>();
    let factions = shell
        .loading_slots
        .as_ref()
        .expect("resolved loading players")
        .factions
        .iter()
        .copied()
        .zip(&configuration.slots)
        .filter_map(|(faction, slot)| slot.occupied.then_some(faction))
        .collect::<Vec<_>>();
    let root = shell.root.clone();
    let progress = Arc::clone(&shell.progress);
    let cancelled = Arc::clone(&shell.cancelled);
    cancelled.store(false, Ordering::Relaxed);
    progress.store(0, Ordering::Relaxed);
    eprintln!("Selected map loading started: path={path}");
    let task = std::thread::spawn(move || {
        let mut prepared = World::new();
        if let Some(overlay) = overlay {
            prepared.insert_resource(overlay);
        }
        prepared.insert_resource(preferences);
        prepared.insert_resource(Progress {
            completed: Arc::clone(&progress),
            cancelled: Arc::clone(&cancelled),
        });
        maps::validate_request(&prepared, &root, &path).map_err(|error| error.to_string())?;
        if cancelled.load(Ordering::Relaxed) {
            return Err("Map loading cancelled".to_owned());
        }
        let settings = load_map_configured(
            &mut prepared,
            &root,
            &LoadConfiguration::normal(&factions),
            &path,
            false,
        )
        .map_err(|error| error.to_string())?;
        configuration
            .start(&mut prepared.resource_mut::<Match>())
            .map_err(|error| error.to_string())?;
        // LOAD_PROGRESS_POST_INITIAL_NETWORK_BUILDINGS, also used for local skirmish.
        progress.store(90, Ordering::Relaxed);
        Ok((prepared, settings))
    });
    let mut shell = world.resource_mut::<Shell>();
    shell.task = Some(task);
    shell.started = Some(Instant::now());
}

fn prepare_loading_screen(
    world: &mut World,
    configuration: &Configuration,
) -> Result<(), Box<dyn Error>> {
    let data = world.resource::<UiData>();
    let starts: Vec<_> = data.map_starts.iter().map(Vec2::to_array).collect();
    let slots = generals_sim::skirmish::resolve_player_slots_from_factions(
        &configuration.slots,
        configuration.seed,
        data.color_labels.len(),
        &starts,
        &configuration.faction_choices,
    )?;
    let music = data.loading.music(slots.factions[0]).to_owned();
    let assets = crate::content::content_overlay::assets(
        &world.resource::<Shell>().root,
        world.get_resource::<crate::content::content_overlay::ContentOverlay>(),
    )?;
    world
        .resource_mut::<crate::source_audio::SourceAudio>()
        .begin_load_screen(&assets, &music)?;
    world.resource_mut::<Shell>().loading_slots = Some(slots);
    Ok(())
}

fn reject(world: &mut World, reason: &str) {
    eprintln!("Unable to load selected original map: {reason}");
    if let Some(mut maps) = world.get_resource_mut::<MapSelection>() {
        let current = maps.current;
        maps.reject(current, reason.to_owned());
        maps.open = false;
    }
    let mut shell = world.resource_mut::<Shell>();
    shell.start_requested = false;
    shell.setup_requested = false;
    shell.task = None;
    shell.loading_slots = None;
    world
        .resource_mut::<crate::source_audio::SourceAudio>()
        .end_load_screen();
    world.resource_mut::<playtest_ui::Menu>().map_unavailable();
}

fn commit(world: &mut World, mut prepared: World, settings: CameraSettings) {
    let name = world.resource::<UiData>().preferences.name.clone();
    let menu = world
        .remove_resource::<playtest_ui::Menu>()
        .expect("shell menu");
    // Keep already uploaded chooser previews when the map-specific controls replace UiData.
    for entry in &world.resource::<MapSelection>().maps {
        if let Some(handle) = world.resource::<UiData>().handles.get(&entry.preview) {
            prepared
                .resource_mut::<UiData>()
                .handles
                .insert(entry.preview.clone(), handle.clone());
        }
    }
    crate::source_audio::finish_load_screen(world);
    crate::source_audio::retire_map_players(world);
    maps::clear_scene(world);
    install_resources(world, &mut prepared);
    world
        .resource::<Shell>()
        .progress
        .store(91, Ordering::Relaxed);
    world.resource_mut::<UiData>().preferences.name = name;
    let (index, title) = {
        let maps = world.resource::<MapSelection>();
        (maps.current, maps.maps[maps.current].title.clone())
    };
    world.resource_mut::<UiData>().map_title = title;
    world.resource_mut::<MapSelection>().commit(index);
    world.insert_resource(CameraRig {
        motion: crate::playtest::CameraMotion::default(),
        focus: Vec2::ZERO,
        distance: settings.max_height,
        generation: u32::MAX,
        settings,
    });
    let result = maps::setup_scene(world);
    world
        .resource::<Shell>()
        .progress
        .store(93, Ordering::Relaxed);
    world.insert_resource(menu);
    if let Err(error) = result {
        error!("Selected-map presentation setup failed: {error}");
        world.write_message(AppExit::error());
        return;
    }
    let shell = world.resource::<Shell>();
    shell.progress.store(100, Ordering::Relaxed);
    eprintln!(
        "Selected map committed: elapsed_ms={:.3}",
        shell
            .started
            .expect("map load started")
            .elapsed()
            .as_secs_f64()
            * 1000.0
    );
}

fn transfer<R: Resource>(world: &mut World, prepared: &mut World) {
    world.insert_resource(
        prepared
            .remove_resource::<R>()
            .unwrap_or_else(|| panic!("{}", std::any::type_name::<R>())),
    );
}

pub(super) fn install_resources(world: &mut World, prepared: &mut World) {
    world.remove_resource::<crate::world::shell_presentation::Settings>();
    transfer::<Match>(world, prepared);
    transfer::<super::saved_match::Loaded>(world, prepared);
    transfer::<crate::effects::projectile_render::Projectiles>(world, prepared);
    prepared
        .remove_resource::<crate::effects::particles::Particles>()
        .expect("prepared map particles")
        .install(world);
    transfer::<crate::effects::w3d_emitter::Emitters>(world, prepared);
    transfer::<crate::effects::physical_debris::Models>(world, prepared);
    transfer::<crate::effects::laser_beam::Lasers>(world, prepared);
    transfer::<crate::world::structure_view::Structures>(world, prepared);
    transfer::<crate::world::sway::Sway>(world, prepared);
    transfer::<crate::effects::projectile_stream::Streams>(world, prepared);
    transfer::<crate::effects::particles::orientation::Orientation>(world, prepared);
    transfer::<crate::model_animation::garrison::Guns>(world, prepared);
    transfer::<crate::world::visibility_view::Fog>(world, prepared);
    transfer::<crate::hud::radar::Radar>(world, prepared);
    transfer::<crate::source_audio::SourceAudio>(world, prepared);
    transfer::<crate::world::terrain::Terrain>(world, prepared);
    transfer::<crate::playtest_view::Models>(world, prepared);
    transfer::<crate::world::water_view::WaterView>(world, prepared);
    transfer::<crate::world::weather_view::WeatherView>(world, prepared);
    transfer::<crate::model_animation::Animations>(world, prepared);
    transfer::<crate::model_animation::draw_visibility::DrawVisibility>(world, prepared);
    transfer::<crate::playtest_view::WorldObjects>(world, prepared);
    transfer::<crate::world::tree_buffer::shadows::Shadows>(world, prepared);
    transfer::<crate::models::model_shadows::Casters>(world, prepared);
    transfer::<crate::render::occlusion::Settings>(world, prepared);
    transfer::<crate::model_animation::TerrainTracks>(world, prepared);
    transfer::<UiData>(world, prepared);
    transfer::<crate::hud::sticky_bomb_icons::Art>(world, prepared);
    transfer::<crate::hud::world_hover::Style>(world, prepared);
    transfer::<crate::input::Mouse>(world, prepared);
    transfer::<crate::hud::move_hint::MoveHints>(world, prepared);
    transfer::<crate::render::dynamic_lod::DynamicLod>(world, prepared);
    transfer::<crate::settings::graphics_settings::Presets>(world, prepared);
    transfer::<crate::settings::graphics_settings::GameLod>(world, prepared);
    transfer::<crate::hud::income::FloatingRules>(world, prepared);
    transfer::<crate::hud::income::map_crates::Feedback>(world, prepared);
    transfer::<crate::hud::notifications::Notifications>(world, prepared);
    transfer::<crate::effects::weapon_fx::WeaponFx>(world, prepared);
    transfer::<crate::effects::horde_decal::HordeDecals>(world, prepared);
    transfer::<crate::effects::spectre_decals::SpectreDecals>(world, prepared);
    transfer::<crate::effects::particle_uplink::Presentation>(world, prepared);
    transfer::<crate::hud::lockon_cursor::LockonCursors>(world, prepared);
    transfer::<crate::hud::attack_cursor::AttackCursor>(world, prepared);
    transfer::<crate::hud::radius_cursor::RadiusCursor>(world, prepared);
    transfer::<crate::hud::selection_feedback::Feedback>(world, prepared);
    transfer::<crate::hud::veterancy_feedback::VeterancyFeedback>(world, prepared);
    transfer::<crate::hud::waypoint_display::Waypoints>(world, prepared);
    transfer::<crate::world::stealth_view::Cloaks>(world, prepared);
}

#[cfg(all(test, local_validation))]
pub mod tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/startup_tests.rs"
    ));
}
