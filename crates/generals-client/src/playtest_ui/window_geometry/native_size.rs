//! Reconcile explicit macOS resize requests even when clamping emits no callback.
use bevy::{
    ecs::system::NonSendMarker,
    prelude::*,
    window::{WindowEvent, WindowMode, WindowResized},
};

#[derive(Component)]
pub struct RequestedSize;

pub fn request_resolution(
    commands: &mut Commands,
    entity: Entity,
    window: &mut Window,
    requested: [u32; 2],
) {
    if let WindowMode::Fullscreen(selection, _) | WindowMode::BorderlessFullscreen(selection) =
        window.mode
    {
        // The monitor advertises physical modes. Select the best matching
        // bit depth/refresh pair and let winit perform the exclusive switch.
        commands.queue(move |world: &mut World| {
            let monitor = world
                .get::<bevy::window::OnMonitor>(entity)
                .and_then(|on| world.get::<bevy::window::Monitor>(on.0));
            let mode = monitor
                .and_then(|monitor| {
                    monitor
                        .video_modes
                        .iter()
                        .filter(|mode| {
                            mode.physical_size.to_array() == requested && mode.bit_depth >= 24
                        })
                        .max_by_key(|mode| (mode.bit_depth, mode.refresh_rate_millihertz))
                })
                .copied();
            if let Some(mode) = mode
                && let Some(mut window) = world.get_mut::<Window>(entity)
            {
                window.mode = WindowMode::Fullscreen(
                    selection,
                    bevy::window::VideoModeSelection::Specific(mode),
                );
            }
        });
    }
    request_size(commands, entity, window, requested);
}

pub fn request_size(
    commands: &mut Commands,
    entity: Entity,
    window: &mut Window,
    requested: [u32; 2],
) {
    let previous = window.physical_size();
    window
        .resolution
        .set_physical_resolution(requested[0], requested[1]);
    if window.physical_size() != previous {
        let resized = WindowResized {
            window: entity,
            width: window.width(),
            height: window.height(),
        };
        // camera_system observes resize messages, not changed Window components.
        // Refresh every shared-target camera before this frame's extraction;
        // a later backend clamp is reconciled through the same message path.
        commands.queue(move |world: &mut World| {
            world.write_message(resized.clone());
            world.write_message(WindowEvent::WindowResized(resized));
        });
    }
    if cfg!(target_os = "macos") {
        commands.entity(entity).insert(RequestedSize);
    }
}

pub fn reconcile_requested_size(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut Window), With<RequestedSize>>,
    mut resized: MessageWriter<WindowResized>,
    mut events: MessageWriter<WindowEvent>,
    _main_thread: NonSendMarker,
) {
    if pending.is_empty() {
        return;
    }
    // First runs after the preceding Last issued NSWindow::setContentSize.
    // That call updates the native client rectangle synchronously, even when
    // the same clamped size produces no frameDidChange/Resized callback.
    bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
        for (entity, mut window) in &mut pending {
            commands.entity(entity).remove::<RequestedSize>();
            let Some(backend) = windows.get_window(entity) else {
                continue;
            };
            let actual = backend.inner_size();
            if let Some(event) =
                observe_size(&mut window, entity, UVec2::new(actual.width, actual.height))
            {
                resized.write(event.clone());
                events.write(WindowEvent::WindowResized(event));
            }
        }
    });
}

fn observe_size(window: &mut Window, entity: Entity, actual: UVec2) -> Option<WindowResized> {
    if window.physical_size() == actual {
        return None;
    }
    window
        .resolution
        .set_physical_resolution(actual.x, actual.y);
    Some(WindowResized {
        window: entity,
        width: window.width(),
        height: window.height(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::WindowResolution;

    #[test]
    fn repeated_clamped_requests_restore_actual_client_pixels_and_notify_cameras() {
        let mut world = World::new();
        world.init_resource::<Messages<WindowResized>>();
        world.init_resource::<Messages<WindowEvent>>();
        let entity = world.spawn_empty().id();
        let mut window = Window {
            resolution: WindowResolution::new(3600, 2196).with_scale_factor_override(2.0),
            ..default()
        };
        // Each request represents a fresh Options Accept with an unchanged native
        // clamped client. No backend resize callback occurs in this scenario.
        for _ in 0..3 {
            request_resolution(&mut world.commands(), entity, &mut window, [3600, 2260]);
            world.flush();
            assert_eq!(window.physical_size(), UVec2::new(3600, 2260));
            assert_eq!(
                world.get::<RequestedSize>(entity).is_some(),
                cfg!(target_os = "macos")
            );
            let event = observe_size(&mut window, entity, UVec2::new(3600, 2196)).unwrap();
            assert_eq!(event.window, entity);
            assert_eq!(
                [event.width, event.height].map(f32::to_bits),
                [1800.0_f32, 1098.0].map(f32::to_bits)
            );
            assert_eq!(window.physical_size(), UVec2::new(3600, 2196));
            assert!(observe_size(&mut window, entity, UVec2::new(3600, 2196)).is_none());
            world.entity_mut(entity).remove::<RequestedSize>();
        }
        // Revert and a normal supported resolution use the same request path.
        request_resolution(&mut world.commands(), entity, &mut window, [1280, 800]);
        assert!(observe_size(&mut window, entity, UVec2::new(1280, 800)).is_none());
        assert_eq!(window.size(), Vec2::new(640.0, 400.0));
    }

    #[test]
    fn programmatic_resize_updates_all_shared_camera_targets_before_extraction() {
        use bevy::{
            asset::AssetEvent,
            ecs::{schedule::SingleThreadedExecutor, system::RunSystemOnce},
            render::{camera::camera_system, texture::ManualTextureViews},
            window::{PrimaryWindow, WindowCreated, WindowScaleFactorChanged},
        };
        let mut world = World::new();
        world.init_resource::<Messages<WindowResized>>();
        world.init_resource::<Messages<WindowCreated>>();
        world.init_resource::<Messages<WindowScaleFactorChanged>>();
        world.init_resource::<Messages<WindowEvent>>();
        world.init_resource::<Messages<AssetEvent<Image>>>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<ManualTextureViews>();
        let window = world
            .spawn((
                Window {
                    resolution: WindowResolution::new(1280, 800).with_scale_factor_override(2.0),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        let cameras = [
            world.spawn(Camera3d::default()).id(),
            world.spawn(Camera3d::default()).id(),
            world.spawn(Camera2d).id(),
        ];
        let mut prepare = Schedule::default();
        prepare.set_executor(SingleThreadedExecutor::new());
        prepare.add_systems(camera_system);
        prepare.run(&mut world);
        for size in [[1920, 1200], [1280, 800], [1600, 1000], [800, 600]] {
            world.clear_trackers();
            // The world projection changes during camera control; other scene
            // and UI cameras retain their projection until camera_system runs.
            world
                .get_mut::<Projection>(cameras[0])
                .unwrap()
                .set_changed();
            world
                .run_system_once(
                    move |mut commands: Commands, mut windows: Query<&mut Window>| {
                        request_resolution(
                            &mut commands,
                            window,
                            &mut windows.get_mut(window).unwrap(),
                            size,
                        );
                    },
                )
                .unwrap();
            prepare.run(&mut world);
            for camera in cameras {
                assert_eq!(
                    world.get::<Camera>(camera).unwrap().physical_target_size(),
                    Some(UVec2::from_array(size))
                );
            }
        }
    }
}
