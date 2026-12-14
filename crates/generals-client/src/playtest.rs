mod map_loading;
#[cfg(all(test, local_validation))]
use map_loading::load_map_inputs;
use map_loading::{load_feedback, load_map_configured};
#[cfg(all(test, local_validation))]
use map_loading::{
    load_map_world, load_navigation, load_unit_art, load_unit_effects, map_settings,
    prepare_simulation,
};
mod app;
#[cfg(any(target_os = "macos", test))]
mod shutdown;
use app::{configure_app, initialize_app};
#[cfg(test)]
use app::{configure_fixed_update, primary_window, restore_created_window};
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
mod camera_controls_tests {
    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/playtest/camera_controls_installed.rs"
    ));
}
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
    content::world_data::{self, CameraSettings},
    control_bar,
    hud::selection_feedback,
    hud::waypoint_display,
    input, playtest_ui, playtest_view, skirmish_data,
    world::terrain::Terrain,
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
            let templates = crate::content::shell_scripts::templates(scripts)?;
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
            && speed > crate::settings::skirmish_preferences::MAX_LIMITED_GAME_SPEED;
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
            crate::settings::skirmish_preferences::UNLIMITED_GAME_SPEED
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
    let fps = if speed > crate::settings::skirmish_preferences::MAX_LIMITED_GAME_SPEED {
        f64::from(LOGIC_FRAMES_PER_SECOND)
    } else {
        f64::from(speed.max(crate::settings::skirmish_preferences::MIN_GAME_SPEED))
    };
    let previous_timestep = fixed.timestep();
    fixed.set_timestep_hz(fps);
    if fixed.timestep() != previous_timestep {
        fixed.discard_overstep(fixed.overstep());
    }
    virtual_time.set_max_delta(fixed.timestep());
}

fn step(
    settings: (
        Res<control_bar::UiData>,
        Res<crate::settings::options_preferences::Preferences>,
    ),
    mut battle: ResMut<Match>,
    mut mouse: ResMut<input::Mouse>,
    mut audio: ResMut<crate::source_audio::SourceAudio>,
    mut enemy_buildings: Local<crate::diagnostics::VictoryStructures>,
    timings: Option<Res<crate::render::render_performance::Timings>>,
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
        app.insert_resource(crate::content::content_overlay::ContentOverlay::load(
            root, path,
        )?);
    }
    let preferences = crate::settings::skirmish_preferences::Preferences::load(
        &root.join("UserData/Options.ini"),
        30,
    )?;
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
