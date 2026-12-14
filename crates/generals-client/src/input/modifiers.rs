//! Recover macOS modifier releases that arrive only as an aggregate OS snapshot.
use super::Mouse;
use bevy::{
    ecs::system::NonSendMarker,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
    window::PrimaryWindow,
    winit::{RawWinitWindowEvent, WINIT_WINDOWS},
};
use winit::{event::WindowEvent, keyboard::Key as NativeKey};

pub fn install(app: &mut App) {
    app.add_systems(PreUpdate, reconcile.after(InputSystems));
}

fn reconcile(
    mut events: MessageReader<RawWinitWindowEvent>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut logical_keys: ResMut<ButtonInput<Key>>,
    mut keyboard: MessageWriter<KeyboardInput>,
    mut mouse: Option<ResMut<Mouse>>,
    _main_thread: NonSendMarker,
) {
    let Ok(window) = windows.single() else {
        events.clear();
        return;
    };
    let window_id =
        WINIT_WINDOWS.with_borrow(|windows| windows.entity_to_winit.get(&window).copied());
    let Some(window_id) = window_id else {
        events.clear();
        return;
    };
    let mut snapshots = [None; 4];
    for event in events.read().filter(|event| event.window_id == window_id) {
        match &event.event {
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                snapshots = [
                    Some(state.shift_key()),
                    Some(state.control_key()),
                    Some(state.alt_key()),
                    Some(state.super_key()),
                ];
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let index = match event.logical_key {
                    NativeKey::Named(winit::keyboard::NamedKey::Shift) => Some(0),
                    NativeKey::Named(winit::keyboard::NamedKey::Control) => Some(1),
                    NativeKey::Named(winit::keyboard::NamedKey::Alt) => Some(2),
                    NativeKey::Named(winit::keyboard::NamedKey::Super) => Some(3),
                    _ => None,
                };
                if let Some(index) = index {
                    // A later native key event is newer than the snapshot.
                    snapshots[index] = None;
                }
            }
            _ => {}
        }
    }
    // Winit's macOS view::update_modifiers cannot emit a modifier KeyboardInput
    // for flagsChanged with keyCode zero, or when recovering flags on a mouse
    // event. Bevy forwards RawWinitWindowEvent but drops ModifiersChanged.
    // An absent OS modifier therefore releases both sides of its stale state.
    // Keep genuine key presses and side identity; no snapshot leaves synthetic
    // keyboard input (including the private background controller) untouched.
    for (snapshot, logical, physical) in [
        (
            snapshots[0],
            Key::Shift,
            [KeyCode::ShiftLeft, KeyCode::ShiftRight],
        ),
        (
            snapshots[1],
            Key::Control,
            [KeyCode::ControlLeft, KeyCode::ControlRight],
        ),
        (
            snapshots[2],
            Key::Alt,
            [KeyCode::AltLeft, KeyCode::AltRight],
        ),
        (
            snapshots[3],
            Key::Super,
            [KeyCode::SuperLeft, KeyCode::SuperRight],
        ),
    ] {
        if snapshot != Some(false) {
            continue;
        }
        logical_keys.release(logical.clone());
        for key in physical {
            if keys.pressed(key) {
                keys.release(key);
                // InputSystems has already run, but the pointer's typed reader
                // runs later. Append the recovered release after any press from
                // this frame so it cannot re-arm placement's force-attack latch.
                keyboard.write(KeyboardInput {
                    key_code: key,
                    logical_key: logical.clone(),
                    state: ButtonState::Released,
                    text: None,
                    repeat: false,
                    window,
                });
                if let Some(mouse) = mouse.as_deref_mut() {
                    mouse.placement_modifiers.event(key, false, false);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;
    use winit::{keyboard::ModifiersState, window::WindowId};

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/input/modifiers/tests.rs"
    ));

    fn application(adapter: bool) -> (App, Entity, WindowId) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin))
            .add_message::<RawWinitWindowEvent>();
        if adapter {
            install(&mut app);
        }
        let window = app.world_mut().spawn(PrimaryWindow).id();
        let native = WindowId::dummy();
        WINIT_WINDOWS.with_borrow_mut(|windows| {
            windows.entity_to_winit.insert(window, native);
        });
        (app, window, native)
    }

    fn press(app: &mut App, window: Entity, key_code: KeyCode, logical_key: Key) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }

    fn snapshot(app: &mut App, native: WindowId, state: ModifiersState) {
        app.world_mut().write_message(RawWinitWindowEvent {
            window_id: native,
            event: WindowEvent::ModifiersChanged(state.into()),
        });
        app.update();
    }

    #[test]
    fn macos_modifier_snapshot_releases_shift_without_a_keyboard_release() {
        for adapter in [false, true] {
            let (mut app, window, native) = application(adapter);
            press(&mut app, window, KeyCode::ShiftLeft, Key::Shift);
            assert!(
                app.world()
                    .resource::<ButtonInput<KeyCode>>()
                    .pressed(KeyCode::ShiftLeft)
            );
            snapshot(&mut app, native, ModifiersState::empty());
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert_eq!(keys.pressed(KeyCode::ShiftLeft), !adapter);
            assert_eq!(keys.just_released(KeyCode::ShiftLeft), adapter);
            assert_eq!(
                app.world()
                    .resource::<ButtonInput<Key>>()
                    .pressed(Key::Shift),
                !adapter
            );
            WINIT_WINDOWS.with_borrow_mut(|windows| windows.entity_to_winit.remove(&window));
        }
    }

    #[test]
    fn macos_modifier_snapshot_preserves_real_shift_and_synthetic_input_without_snapshots() {
        let (mut app, window, native) = application(true);
        press(&mut app, window, KeyCode::ShiftRight, Key::Shift);
        snapshot(&mut app, native, ModifiersState::SHIFT);
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(keys.pressed(KeyCode::ShiftRight));
        assert!(!keys.pressed(KeyCode::ShiftLeft));
        snapshot(&mut app, native, ModifiersState::empty());
        press(&mut app, window, KeyCode::ShiftLeft, Key::Shift);
        app.update();
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(KeyCode::ShiftLeft)
        );
        WINIT_WINDOWS.with_borrow_mut(|windows| windows.entity_to_winit.remove(&window));
    }

    #[test]
    fn macos_modifier_snapshot_releases_both_sides_and_does_not_change_ordinary_keys() {
        let (mut app, window, native) = application(true);
        for key in [KeyCode::ControlLeft, KeyCode::ControlRight] {
            press(&mut app, window, key, Key::Control);
        }
        press(&mut app, window, KeyCode::KeyA, Key::Character("a".into()));
        snapshot(&mut app, native, ModifiersState::empty());
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]));
        assert!(keys.pressed(KeyCode::KeyA));
        WINIT_WINDOWS.with_borrow_mut(|windows| windows.entity_to_winit.remove(&window));
    }

    #[test]
    fn same_frame_recovered_control_release_reaches_the_pointer_typed_reader_after_press() {
        #[derive(Resource)]
        struct Placement(super::super::placement::ForceAttack);

        fn typed(mut events: MessageReader<KeyboardInput>, mut placement: ResMut<Placement>) {
            for event in events.read() {
                placement
                    .0
                    .event(event.key_code, event.state.is_pressed(), event.repeat);
            }
        }

        for adapter in [false, true] {
            let (mut app, window, native) = application(adapter);
            app.insert_resource(Placement(super::super::placement::ForceAttack::new()))
                .add_systems(Update, typed);
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::ControlLeft,
                logical_key: Key::Control,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window,
            });
            snapshot(&mut app, native, ModifiersState::empty());
            assert_eq!(app.world().resource::<Placement>().0.active, !adapter);
            assert_eq!(
                app.world()
                    .resource::<ButtonInput<KeyCode>>()
                    .pressed(KeyCode::ControlLeft),
                !adapter
            );
            app.update();
            assert_eq!(app.world().resource::<Placement>().0.active, !adapter);
            WINIT_WINDOWS.with_borrow_mut(|windows| windows.entity_to_winit.remove(&window));
        }
    }
}
