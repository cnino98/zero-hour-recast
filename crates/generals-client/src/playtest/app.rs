//! Window creation and Bevy schedule registration for the local client.
use super::{
    CameraRig, LOGIC_FRAMES_PER_SECOND, Match, PrimaryWindow, camera_controls, game_speed_pacing,
    input, keyboard, maps, playtest_ui, playtest_view, saved_match, selection_feedback, shell_map,
    startup, step, update_camera, waypoint_display,
};
use bevy::prelude::*;

pub(super) fn primary_window([width, height]: [u32; 2], diagnostic: bool) -> Window {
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

pub(super) fn restore_monitor_scale(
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

pub(super) fn restore_created_window(window: &mut Window, physical: UVec2, scale_factor: f32) {
    // The physical creation request can be clamped by the OS. Keep the actual
    // client extent; repeating the request need not produce another resize event.
    window.resolution.set_scale_factor(scale_factor);
    window.resolution.set_scale_factor_override(None);
    window
        .resolution
        .set_physical_resolution(physical.x, physical.y);
}

pub(super) fn initialize_app(app: &mut App, profile: bool, diagnostic: bool) {
    let size = app
        .world()
        .resource::<crate::settings::options_preferences::Preferences>()
        .applied()
        .resolution;
    configure_lifecycle(app);
    app.insert_resource(Time::<Fixed>::from_hz(f64::from(LOGIC_FRAMES_PER_SECOND)))
        .insert_resource(crate::model_animation::Clock::new())
        .insert_resource(ClearColor(Color::srgb(0.08, 0.10, 0.12)));
    if profile {
        crate::render::render_performance::install(app);
    }
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some({
            let mut window = primary_window(size, profile || diagnostic);
            if std::env::args_os().any(|arg| arg == "--fullscreen") {
                use bevy::window::{MonitorSelection, VideoModeSelection, WindowMode};
                // macOS can omit the desktop size/refresh pair from exclusive
                // modes. Start at desktop size until Options selects a mode.
                window.mode = if cfg!(target_os = "macos") {
                    WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
                } else {
                    WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current)
                };
            }
            window
        }),
        ..default()
    }))
    .add_plugins((
        crate::render::source_ui::SourceUiPlugin,
        crate::render::display_gamma::Plugin,
    ))
    .add_systems(First, restore_monitor_scale)
    .init_resource::<crate::world::light_environment::Frame>()
    .add_plugins(crate::render::source_material::SourceMaterialPlugin)
    .add_plugins(crate::world::tree_material::TreeMaterialPlugin)
    .add_plugins(crate::effects::particles::SmudgePlugin)
    .add_plugins(crate::world::water_view::WaterPlugin)
    .add_plugins(crate::world::weather_view::WeatherPlugin)
    .add_plugins(crate::render::sorted_view::SortedPlugin)
    .add_plugins(crate::models::model_shadow_volume::ShadowVolumePlugin)
    .add_plugins(crate::render::occlusion::OcclusionPlugin)
    .add_plugins(crate::models::model_upload::Plugin)
    .add_systems(
        PostUpdate,
        playtest_view::prepared_meshes::upload_used.before(bevy::asset::AssetEventSystems),
    )
    .add_systems(
        PostUpdate,
        (
            crate::effects::physical_debris::transform,
            crate::world::light_environment::update,
            selection_feedback::tint_models,
            crate::world::stealth_view::render,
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
            crate::hud::move_hint::setup,
            crate::hud::attack_cursor::setup,
            crate::hud::radius_cursor::setup,
            crate::hud::radar::setup.after(playtest_ui::setup),
            crate::hud::notifications::setup,
        )
            .run_if(resource_exists::<Match>),
    );
    playtest_view::visibility_traversal::register(app);
    crate::render::source_material::mappers::register(app);
    crate::render::frame_stats::install(app);
    app.add_systems(
        Startup,
        playtest_ui::shell::setup.run_if(startup::shell_active),
    );
}

pub(super) fn configure_lifecycle(app: &mut App) {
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
    #[cfg(target_os = "macos")]
    super::shutdown::install(app);
    #[cfg(not(target_os = "macos"))]
    app.add_systems(
        Last,
        saved_match::finish_on_exit.after(bevy::window::ExitSystems),
    );
    app.add_systems(
        Last,
        crate::diagnostics::frame_time.run_if(resource_exists::<Match>),
    );
}

pub(super) fn configure_fixed_update(app: &mut App) {
    app.init_resource::<playtest_ui::replay_controls::Controls>()
        .add_systems(FixedFirst, playtest_ui::replay_controls::fixed_first)
        .add_systems(FixedLast, playtest_ui::replay_controls::fixed_last);
    app.add_systems(
        FixedUpdate,
        (
            playtest_ui::result_tick.run_if(startup::playable),
            crate::source_audio::music_tick.run_if(startup::playable),
            (crate::effects::weapon_fx::record, step).chain(),
            crate::world::terrain::changes::update,
            crate::source_audio::burning_tick,
            crate::world::stealth_view::record,
            crate::source_audio::container_tick,
            crate::source_audio::research_tick,
            crate::hud::veterancy_feedback::record,
            crate::hud::income::record,
            crate::hud::income::map_crates::record,
            crate::effects::particles::view_shake::prepare,
            crate::effects::weapon_fx::record,
            crate::effects::laser_beam::record,
            crate::effects::particles::step,
            crate::hud::notifications::record.run_if(startup::playable),
            crate::hud::sabotage_feedback::record,
            crate::hud::hijacker_feedback::record,
            crate::source_audio::strategy_tick,
        )
            .chain()
            .run_if(resource_exists::<Match>)
            .run_if(playtest_ui::replay_controls::fixed_admitted),
    );
}

pub(super) fn configure_player_input(app: &mut App) {
    app.add_systems(
        Update,
        (
            (
                playtest_ui::name_input,
                (
                    crate::content::map_selection::pointer_input,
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
            (crate::hud::radar::input, input::pointer)
                .chain()
                .run_if(startup::playable),
            crate::diagnostics::update,
            (
                crate::hud::radius_cursor::update,
                crate::hud::attack_cursor::update,
                input::draw_region,
                waypoint_display::update,
            )
                .chain()
                .run_if(startup::playable),
            crate::model_animation::update_clock,
            crate::hud::move_hint::update.run_if(startup::playable),
        )
            .chain()
            .run_if(resource_exists::<Match>),
    );
}

pub(super) fn configure_app(app: &mut App) {
    configure_player_input(app);
    app.add_systems(
        Update,
        (
            (
                crate::effects::weapon_fx::record,
                crate::world::tree_buffer::clear,
                crate::effects::laser_beam::update_native,
            )
                .chain(),
            crate::world::sway::update.after(crate::settings::graphics_settings::update),
            (
                playtest_view::render,
                crate::model_animation::initialize,
                crate::model_animation::initialize_world,
                playtest_view::ghosts::update,
            )
                .chain(),
            (
                crate::effects::physical_debris::update,
                crate::effects::physical_debris::animation::update,
            )
                .chain()
                .after(crate::model_animation::update_clock)
                .after(playtest_view::render),
            crate::models::aircraft_pose::update.after(playtest_view::render),
            crate::effects::projectile_render::update,
            crate::effects::projectile_stream::update,
            crate::effects::weapon_fx::update,
            crate::effects::weapon_fx::update_ropes,
            crate::effects::scorch::update,
            (
                crate::model_animation::update,
                crate::model_animation::treads::update
                    .after(crate::model_animation::update)
                    .before(selection_feedback::tint_models),
                crate::model_animation::update_tracks
                    .after(crate::settings::graphics_settings::update),
                crate::effects::particles::advance,
            )
                .chain(),
            (
                crate::effects::particles::update,
                crate::effects::w3d_emitter::update
                    .after(crate::effects::weapon_fx::record)
                    .after(crate::model_animation::update_clock),
            )
                .chain(),
            crate::model_animation::attachments::update,
            crate::effects::horde_decal::update,
            crate::model_animation::update_world,
            crate::model_animation::garrison::update,
            crate::effects::laser_beam::update,
            crate::world::supply_presentation::update,
        )
            .chain()
            .after(crate::hud::move_hint::update)
            .run_if(resource_exists::<Match>),
    );
    crate::models::model_shadows::configure(app);
    configure_presentation(app);
    playtest_ui::shell::configure(app);
    shell_map::configure(app);
    app.add_systems(Update, playtest_view::capture);
}

pub(super) fn configure_ui_geometry(app: &mut App) {
    app.add_systems(
        Update,
        crate::settings::graphics_settings::msaa::configure
            .run_if(resource_exists::<crate::settings::options_preferences::Preferences>),
    );
    app.add_systems(
        Update,
        crate::settings::graphics_settings::update
            .after(playtest_ui::options::ApplyOptions)
            .run_if(resource_exists::<crate::settings::graphics_settings::GameLod>),
    );
    app.add_systems(
        Update,
        crate::source_texture::levels::update
            .after(crate::settings::graphics_settings::update)
            .run_if(resource_exists::<crate::settings::graphics_settings::GameLod>)
            .run_if(resource_exists::<crate::source_texture::levels::Textures>),
    );
    app.add_systems(
        Update,
        crate::render::source_material::terrain::update_noise
            .after(crate::model_animation::update_clock)
            .after(crate::settings::graphics_settings::update)
            .run_if(resource_exists::<crate::render::source_material::terrain::Noise>)
            .run_if(resource_exists::<crate::settings::graphics_settings::GameLod>)
            .run_if(resource_exists::<CameraRig>),
    );
    crate::render::fonts::configure(app);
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

pub(super) fn configure_world_effects(app: &mut App) {
    app.add_systems(
        PostUpdate,
        crate::render::dynamic_lod::update.run_if(resource_exists::<Match>),
    );
    app.add_systems(
        Update,
        (
            crate::hud::world_hover::spawn,
            crate::hud::world_hover::update,
        )
            .chain()
            .after(input::pointer)
            .run_if(startup::playable)
            .run_if(resource_exists::<crate::hud::world_hover::Style>),
    );
    app.add_systems(
        Update,
        (
            crate::effects::spectre_decals::update,
            crate::hud::lockon_cursor::update.run_if(startup::playable),
            crate::effects::particle_uplink::update.after(crate::model_animation::update_world),
        )
            .run_if(resource_exists::<Match>),
    );
    app.add_systems(
        Update,
        crate::world::scenery_clear::update
            .after(crate::model_animation::update_world)
            .run_if(resource_exists::<Match>),
    );
    app.add_systems(
        Update,
        (
            selection_feedback::update_flashes,
            crate::world::stealth_view::fade,
        )
            .chain()
            .after(crate::world::sway::update)
            .before(playtest_view::render)
            .run_if(resource_exists::<Match>),
    );
}

pub(super) fn configure_presentation(app: &mut App) {
    configure_ui_geometry(app);
    configure_world_effects(app);
    app.add_systems(
        Update,
        (
            (
                selection_feedback::health_bars,
                crate::hud::sticky_bomb_icons::update,
                crate::hud::veterancy_feedback::insignia,
                crate::hud::veterancy_feedback::animations,
                crate::hud::income::map_crates::animations,
                crate::hud::income::update,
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
            crate::hud::notifications::update,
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
                crate::content::map_selection::update,
                crate::content::map_selection::update_setup_markers,
                playtest_ui::update_tooltips,
            )
                .chain(),
            (
                crate::hud::radar::update,
                crate::hud::radar::hero_update,
                crate::hud::radar::view_box,
                crate::hud::radar::event_update,
            )
                .chain(),
        )
            .chain()
            .after(crate::world::supply_presentation::update)
            .run_if(startup::playable),
    );
    app.add_systems(
        Update,
        (
            crate::effects::particles::orientation::update,
            crate::world::visibility_view::update,
            crate::world::tree_buffer::draw.after(crate::settings::graphics_settings::update),
        )
            .chain()
            .after(crate::world::supply_presentation::update)
            .run_if(resource_exists::<Match>),
    );
}
