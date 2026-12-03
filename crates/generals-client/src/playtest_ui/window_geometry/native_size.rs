//! Reconcile explicit macOS resize requests even when clamping emits no callback.
use bevy::{
    ecs::system::NonSendMarker,
    prelude::*,
    window::{WindowEvent, WindowResized},
};

#[derive(Component)]
pub struct RequestedSize;

pub fn request_resolution(
    commands: &mut Commands,
    entity: Entity,
    window: &mut Window,
    requested: [u32; 2],
) {
    window
        .resolution
        .set_physical_resolution(requested[0], requested[1]);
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
}
