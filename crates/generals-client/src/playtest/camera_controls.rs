//! Native tactical view input and projection; shell camera has its own scripted consumer.
use super::{CameraRig, Match, camera_motion, camera_terrain};
use crate::{
    content::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER},
    playtest_ui, playtest_view,
    world::terrain::Terrain,
};
use bevy::{
    ecs::system::SystemParam, input::mouse::AccumulatedMouseScroll, prelude::*,
    window::PrimaryWindow,
};
use generals_sim::skirmish::LOGIC_FRAMES_PER_SECOND_REAL;

#[derive(SystemParam)]
pub struct Controls<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    time: Res<'w, Time<Real>>,
    mouse: Res<'w, crate::input::Mouse>,
    battle: Res<'w, Match>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    buttons: Option<Res<'w, ButtonInput<MouseButton>>>,
    preferences: Option<Res<'w, crate::settings::options_preferences::Preferences>>,
    layers: Query<'w, 's, (&'static playtest_ui::Layer, &'static Visibility)>,
}

pub fn camera_controls(
    inputs: Controls,
    mut rig: ResMut<CameraRig>,
    mut pointer: Local<camera_motion::Pointer>,
) {
    inputs.run(&mut rig, &mut pointer);
}

impl Controls<'_, '_> {
    fn run(self, rig: &mut CameraRig, pointer: &mut camera_motion::Pointer) {
        const MIN_CAMERA_UPDATE_FPS: f32 = 5.0;
        if self.battle.simulation.is_shell() {
            return;
        }
        self.initialize(rig, pointer);
        let was_scrolling = rig.motion.scroll.iter().any(|value| *value != 0.0);
        rig.motion.scroll = [0.0; 2];
        if !self.admitted() {
            return;
        }
        let direction = self.direction();
        // Native FramePacer wall-time ratio floors update FPS at five, regardless of logic speed.
        let frame_ratio =
            LOGIC_FRAMES_PER_SECOND_REAL * self.time.delta_secs().min(1.0 / MIN_CAMERA_UPDATE_FPS);
        self.keyboard(rig, frame_ratio);
        self.pointer(rig, pointer, was_scrolling, direction);
        let physical_size = self.window.physical_size().as_vec2();
        let device = self.device(rig, pointer, direction, frame_ratio);
        let scroll = &self.scroll;
        rig.motion.scroll = device.to_array();
        if device != Vec2::ZERO {
            rig.motion.cancel_rotation();
        }
        let view_scale = 2.0 * (50.0_f32.to_radians() * 0.5).tan() / physical_size.x.max(1.0);
        let screen_delta = device * (250.0 * view_scale * SOURCE_TO_RENDER);
        let rotation = Mat2::from_angle(rig.settings.yaw);
        rig.focus += rotation * screen_delta;
        if scroll.delta.y != 0.0 {
            rig.motion.invalidate_bounds();
            rig.motion.cancel_rotation();
        }
        // RAW_MOUSE_WHEEL spin * View::ZoomHeightPerSecond (10 native units).
        rig.distance =
            (rig.distance - scroll.delta.y).clamp(rig.settings.min_height, rig.settings.max_height);
    }
    fn initialize(&self, rig: &mut CameraRig, pointer: &mut camera_motion::Pointer) {
        let battle = &self.battle;
        let keys = &self.keys;
        if rig.generation != battle.generation {
            // GameLogic::startGame selects the local slot's authored Player_N_Start,
            // before considering any objects placed on the map or starting units.
            let position = if battle.observing_from_start() {
                rig.settings.observer_position
            } else {
                battle
                    .simulation
                    .player_start(0)
                    .map_or([50.0; 2], |start| start.position)
            };
            rig.focus = Vec2::from_array(position) * SOURCE_TO_RENDER;
            rig.generation = battle.generation;
            rig.distance = rig.settings.max_height;
            rig.settings.yaw = rig.settings.default_yaw;
            rig.settings.pitch = rig.settings.default_pitch;
            rig.motion = camera_motion::State::default();
            *pointer = camera_motion::Pointer::default();
        } else if battle.started
            && !battle.paused
            && battle.simulation.end_game_at.is_none()
            && keys.just_pressed(KeyCode::KeyH)
            && !keys.any_pressed([
                KeyCode::ControlLeft,
                KeyCode::ControlRight,
                KeyCode::ShiftLeft,
                KeyCode::ShiftRight,
                KeyCode::AltLeft,
                KeyCode::AltRight,
            ])
            && let Some(position) = battle
                .simulation
                .home_camera_position(battle.viewed_player())
        {
            rig.focus = Vec2::from_array(position) * SOURCE_TO_RENDER;
            let ground = camera_terrain::height(
                |point| {
                    battle
                        .simulation
                        .ground_height((point * RENDER_TO_SOURCE).to_array())
                        * SOURCE_TO_RENDER
                },
                rig.focus,
            );
            rig.motion.look_at(ground);
        }
    }
    fn admitted(&self) -> bool {
        let window = &self.window;
        let battle = &self.battle;
        let mouse = &self.mouse;
        let modal = self.layers.iter().any(|(layer, visible)| {
            *visible != Visibility::Hidden
                && matches!(
                    layer,
                    playtest_ui::Layer::Pause
                        | playtest_ui::Layer::Options
                        | playtest_ui::Layer::Library
                        | playtest_ui::Layer::Results
                        | playtest_ui::Layer::Confirmation(_)
                )
        });
        if !window.focused
            || !battle.started
            || modal
            || battle.simulation.end_game_at.is_some()
            || mouse.dragging
        {
            return false;
        }
        true
    }
    fn direction(&self) -> Vec2 {
        let keys = &self.keys;
        let window = &self.window;
        let preferences = &self.preferences;
        let mut direction = Vec2::ZERO;
        if keys.pressed(KeyCode::ArrowUp) {
            direction.y += 1.0;
        }
        if keys.pressed(KeyCode::ArrowDown) {
            direction.y -= 1.0;
        }
        if keys.pressed(KeyCode::ArrowLeft) {
            direction.x -= 1.0;
        }
        if keys.pressed(KeyCode::ArrowRight) {
            direction.x += 1.0;
        }
        let physical_size = window.physical_size().as_vec2();
        let edge_mode = preferences.as_deref().map_or(
            2,
            crate::settings::options_preferences::Preferences::screen_edge_scroll_mode,
        );
        let edge_bit = if matches!(window.mode, bevy::window::WindowMode::Windowed) {
            1
        } else {
            2
        };
        if direction == Vec2::ZERO
            && edge_mode & edge_bit != 0
            && let Some(cursor) = window.physical_cursor_position()
        {
            if cursor.x < 3.0 {
                direction.x -= 1.0;
            }
            if cursor.x >= physical_size.x - 3.0 {
                direction.x += 1.0;
            }
            if cursor.y < 3.0 {
                direction.y += 1.0;
            }
            if cursor.y >= physical_size.y - 3.0 {
                direction.y -= 1.0;
            }
        }
        direction
    }
    fn keyboard(&self, rig: &mut CameraRig, frame_ratio: f32) {
        let keys = &self.keys;
        let no_modifiers = !keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ]);
        if no_modifiers {
            let rotate = f32::from(u8::from(keys.pressed(KeyCode::Numpad6)))
                - f32::from(u8::from(keys.pressed(KeyCode::Numpad4)));
            if rotate != 0.0 {
                rig.motion.cancel_rotation();
            }
            let yaw_delta = rotate * rig.settings.rotate_speed * frame_ratio;
            rig.settings.yaw = camera_motion::angle(rig.settings.yaw + yaw_delta);
            let zoom = f32::from(u8::from(keys.pressed(KeyCode::Numpad2)))
                - f32::from(u8::from(keys.pressed(KeyCode::Numpad8)));
            if zoom != 0.0 {
                rig.motion.invalidate_bounds();
                rig.motion.cancel_rotation();
            }
            let zoom_delta = zoom * frame_ratio;
            rig.distance =
                (rig.distance + zoom_delta).clamp(rig.settings.min_height, rig.settings.max_height);
            if keys.just_pressed(KeyCode::Numpad5) {
                rig.settings.yaw = rig.settings.default_yaw;
                rig.settings.pitch = rig.settings.default_pitch;
                rig.distance = rig.settings.max_height;
                rig.motion = camera_motion::State::default();
            }
        }
        if keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
            && !keys.any_pressed([
                KeyCode::ShiftLeft,
                KeyCode::ShiftRight,
                KeyCode::AltLeft,
                KeyCode::AltRight,
            ])
        {
            let yaw = rig.settings.yaw;
            if keys.just_pressed(KeyCode::Numpad4) {
                rig.motion.rotate_eighth_turn(yaw, false);
            } else if keys.just_pressed(KeyCode::Numpad6) {
                rig.motion.rotate_eighth_turn(yaw, true);
            }
        }
    }
    fn pointer(
        &self,
        rig: &mut CameraRig,
        pointer: &mut camera_motion::Pointer,
        was_scrolling: bool,
        direction: Vec2,
    ) {
        let buttons = &self.buttons;
        let window = &self.window;
        let mouse = &self.mouse;
        let time = &self.time;
        let preferences = &self.preferences;
        if let Some(buttons) = buttons.as_deref() {
            let cursor = window.physical_cursor_position();
            if buttons.just_pressed(MouseButton::Right)
                && !was_scrolling
                && direction == Vec2::ZERO
                && (!mouse.alternate_mouse()
                    || preferences.as_deref().is_none_or(
                        crate::settings::options_preferences::Preferences::right_mouse_scroll_with_alternate,
                    ))
            {
                pointer.right = cursor;
            }
            if !buttons.pressed(MouseButton::Right) {
                pointer.right = None;
            }
            if buttons.just_pressed(MouseButton::Middle) {
                pointer.middle =
                    cursor.map(|point| (point, rig.settings.yaw, time.elapsed_secs_f64()));
            }
            if let (Some((anchor, angle, at)), Some(cursor)) = (pointer.middle, cursor) {
                if buttons.just_released(MouseButton::Middle) {
                    let delta = cursor - anchor;
                    // Native CLICK_DURATION_MSEC/PIXEL_OFFSET; preserve its signed Y comparison.
                    if delta.x.abs() <= 5.0
                        && delta.y <= 5.0
                        && (time.elapsed_secs_f64() - at) * 1000.0 < 167.0
                    {
                        rig.settings.yaw = rig.settings.default_yaw;
                        rig.settings.pitch = rig.settings.default_pitch;
                        rig.distance = rig.settings.max_height;
                        rig.motion = camera_motion::State::default();
                    }
                    pointer.middle = None;
                } else if buttons.pressed(MouseButton::Middle) {
                    let delta = 0.01 * (cursor.x - anchor.x);
                    let mut target = angle + delta;
                    if mouse.force_attack_mode() {
                        let snap = 45_f32.to_radians();
                        target = (target / snap + 0.5).floor() * snap;
                    }
                    rig.motion.cancel_rotation();
                    rig.settings.yaw = camera_motion::angle(target);
                }
            }
        }
    }
    fn device(
        &self,
        rig: &CameraRig,
        pointer: &mut camera_motion::Pointer,
        direction: Vec2,
        frame_ratio: f32,
    ) -> Vec2 {
        let window = &self.window;
        let preferences = &self.preferences;
        let physical_size = window.physical_size().as_vec2();
        if let (Some(anchor), Some(cursor)) =
            (&mut pointer.right, window.physical_cursor_position())
        {
            if preferences
                .as_deref()
                .is_some_and(crate::settings::options_preferences::Preferences::move_scroll_anchor)
            {
                *anchor = anchor.clamp(cursor - physical_size * 0.5, cursor + physical_size * 0.5);
            }
            let delta = cursor - *anchor;
            let length = delta.length();
            let direction = if length > 0.0 {
                delta / length
            } else {
                Vec2::ZERO
            };
            Vec2::new(
                rig.settings.horizontal_scroll
                    * frame_ratio
                    * length
                    * direction.x
                    * 2.0
                    * rig.settings.scroll_factor,
                -rig.settings.vertical_scroll
                    * frame_ratio
                    * length
                    * direction.y
                    * 2.0
                    * rig.settings.scroll_factor,
            )
        } else {
            Vec2::new(
                direction.x
                    * rig.settings.horizontal_scroll
                    * frame_ratio
                    * 200.0
                    * rig.settings.scroll_factor,
                direction.y
                    * rig.settings.vertical_scroll
                    * frame_ratio
                    * 200.0
                    * rig.settings.scroll_factor,
            )
        }
    }
}

#[derive(SystemParam)]
pub struct ViewInputs<'w> {
    shell: Option<Res<'w, Match>>,
    controls: Option<Res<'w, crate::playtest_ui::replay_controls::Controls>>,
    terrain: Res<'w, Terrain>,
    particles: Res<'w, crate::effects::particles::Particles>,
    time: Res<'w, Time<Real>>,
}
pub fn update_camera(
    inputs: ViewInputs,
    rig: ResMut<CameraRig>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<
        (&mut Transform, &mut Projection, &mut Camera),
        With<playtest_view::WorldCamera>,
    >,
    mut audio: ResMut<crate::source_audio::SourceAudio>,
) {
    let ViewInputs {
        shell,
        controls,
        terrain,
        particles,
        time,
    } = inputs;
    let shell = shell.map(Res::into_inner);
    let time = time.into_inner();
    if shell.is_some_and(|battle| battle.simulation.is_shell()) {
        return;
    }
    let particles = particles.into_inner();
    let terrain = terrain.into_inner();
    let rig = rig.into_inner();
    let window = window.into_inner();
    let (mut transform, mut projection, mut camera) = camera.into_inner();
    // W3DView::setWidth/setHeight use 50 degrees horizontally and the original
    // control-bar viewport scale. Bevy's perspective field is vertical.
    let height_fraction = if controls
        .as_deref()
        .is_none_or(crate::playtest_ui::replay_controls::Controls::bar_visible)
    {
        rig.settings.viewport_height
    } else {
        1.0
    };
    let viewport_size =
        (window.resolution.physical_size().as_vec2() * Vec2::new(1.0, height_fraction)).as_uvec2();
    camera.viewport = Some(bevy::camera::Viewport {
        physical_position: UVec2::ZERO,
        physical_size: viewport_size,
        depth: 0.0..1.0,
    });
    if viewport_size.x == 0 || viewport_size.y == 0 {
        return;
    }
    let physical_view = viewport_size.as_vec2();
    let aspect = physical_view.x / physical_view.y;
    let half_fov = ((50.0_f32.to_radians() * 0.5).tan() / aspect).atan();
    if let Projection::Perspective(projection) = &mut *projection {
        projection.fov = 2.0 * half_fov;
        projection.near = 1.0;
    }
    rig.motion.advance_rotation(&mut rig.settings.yaw);
    let ratio = LOGIC_FRAMES_PER_SECOND_REAL * time.delta_secs().min(0.2);
    let ground = camera_terrain::height(|point| terrain.sample(point), rig.focus);
    rig.motion
        .advance(&mut rig.focus, rig.distance, &rig.settings, ratio, ground);
    let offset = rig.motion.offset(&rig.settings);
    let extent = Vec2::new(f32::from(terrain.width), f32::from(terrain.height));
    let margin = rig.motion.margin(offset, half_fov, extent, viewport_size);
    let lower = Vec2::splat(margin);
    let upper = extent - lower;
    if rig.focus.cmplt(lower).any() || rig.focus.cmpgt(upper).any() {
        // Source's 0.1 world-unit epsilon, converted to rendered units.
        let minimum = (lower + Vec2::splat(0.01)).min(extent * 0.5);
        let maximum = (upper - Vec2::splat(0.01)).max(extent * 0.5);
        rig.focus = rig.focus.clamp(minimum, maximum);
    }
    let (eye, focus) = camera_terrain::look_at_height(
        |point| terrain.sample(point),
        rig.focus,
        rig.motion.height(),
        particles.camera_shake(),
        offset,
    );
    if let Projection::Perspective(projection) = &mut *projection {
        projection.far =
            camera_terrain::clip_far(terrain, eye, focus, rig.settings.draw_entire_terrain);
    }
    transform.set_if_neq(Transform::from_translation(eye).looking_at(focus, Vec3::Y));
    audio.set_listener(focus, transform.translation);
}
