use super::*;
use bevy::{
    app::HierarchyPropagatePlugin,
    camera::{ComputedCameraValues, RenderTargetInfo},
    input::{InputPlugin, InputSystems, mouse::MouseButtonInput},
    ui::{UiSystems, ui_focus_system},
    window::{CursorLeft, CursorMoved, WindowFocused, WindowPlugin, WindowResolution},
};

pub(in crate::playtest_ui) fn scene() -> (App, Entity, Entity, [Entity; 2]) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        InputPlugin,
        WindowPlugin {
            primary_window: None,
            ..default()
        },
        HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
        HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
    ))
    .init_resource::<UiScale>()
    .init_resource::<Releases>()
    .add_systems(
        PreUpdate,
        (
            ui_focus_system.in_set(UiSystems::Focus).after(InputSystems),
            collect.after(UiSystems::Focus),
        ),
    )
    .add_systems(Update, bevy::ui::update::propagate_ui_target_cameras);
    let window = app
        .world_mut()
        .spawn((
            Window {
                resolution: WindowResolution::new(1600, 1200).with_scale_factor_override(2.0),
                focused: true,
                ..default()
            },
            PrimaryWindow,
        ))
        .id();
    let camera = app
        .world_mut()
        .spawn(Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1600, 1200),
                    scale_factor: 2.0,
                }),
                ..default()
            },
            ..default()
        })
        .id();
    let parent = app
        .world_mut()
        .spawn((
            Node {
                overflow: Overflow::clip(),
                ..default()
            },
            UiTargetCamera(camera),
            InheritedVisibility::VISIBLE,
            ComputedNode {
                size: Vec2::new(320.0, 48.0),
                inverse_scale_factor: 0.5,
                ..default()
            },
            UiGlobalTransform::from_translation(Vec2::new(360.0, 624.0)),
        ))
        .id();
    let rows = [Vec2::new(360.0, 618.0), Vec2::new(360.0, 646.0)].map(|center| {
        app.world_mut()
            .spawn((
                Button,
                super::super::Action::Start,
                ReleaseButton { armed: false },
                ComputedNode {
                    size: Vec2::new(312.0, 28.0),
                    inverse_scale_factor: 0.5,
                    ..default()
                },
                UiGlobalTransform::from_translation(center),
                InheritedVisibility::VISIBLE,
                ChildOf(parent),
            ))
            .id()
    });
    app.insert_resource(UiStack {
        partition: std::iter::once(0..3).collect(),
        uinodes: vec![parent, rows[0], rows[1]],
    });
    app.update();
    app.update();
    (app, window, camera, rows)
}

pub(in crate::playtest_ui) fn point(app: &mut App, window: Entity, logical: Vec2) {
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .set_cursor_position(Some(logical));
    app.world_mut()
        .write_message(WindowEvent::CursorMoved(CursorMoved {
            window,
            position: logical,
            delta: None,
        }));
}

pub(in crate::playtest_ui) fn mouse(app: &mut App, window: Entity, state: ButtonState) {
    let event = MouseButtonInput {
        window,
        button: MouseButton::Left,
        state,
    };
    app.world_mut().write_message(event);
    app.world_mut()
        .write_message(WindowEvent::MouseButtonInput(event));
}

fn take(app: &mut App, entity: Entity) -> bool {
    app.world_mut()
        .resource_mut::<Releases>()
        .take_clicks()
        .contains(&entity)
}

#[test]
fn coalesced_native_press_release_dispatches_once_after_real_input_and_focus() {
    let (mut app, window, _, rows) = scene();
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    let buttons = app.world().resource::<ButtonInput<MouseButton>>();
    assert!(buttons.just_pressed(MouseButton::Left));
    assert!(buttons.just_released(MouseButton::Left));
    assert_eq!(
        *app.world().get::<Interaction>(rows[0]).unwrap(),
        Interaction::Pressed
    );
    assert!(take(&mut app, rows[0]));
    assert!(!take(&mut app, rows[0]));
    assert!(!take(&mut app, rows[1]));
    app.update();
    assert!(!take(&mut app, rows[0]));
}

#[test]
fn ordered_same_frame_press_origin_and_pointer_leave_reject_wrong_rows() {
    for origin in [Vec2::new(180.0, 309.0), Vec2::new(50.0, 309.0)] {
        let (mut app, window, _, rows) = scene();
        point(&mut app, window, origin);
        mouse(&mut app, window, ButtonState::Pressed);
        point(&mut app, window, Vec2::new(180.0, 320.0));
        mouse(&mut app, window, ButtonState::Released);
        app.update();
        // Bevy's final-frame focus alone says the Hard row was pressed.
        assert_eq!(
            *app.world().get::<Interaction>(rows[1]).unwrap(),
            Interaction::Pressed
        );
        assert!(!take(&mut app, rows[0]));
        assert!(!take(&mut app, rows[1]));
    }
    let (mut app, window, _, rows) = scene();
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    point(&mut app, window, Vec2::new(50.0, 309.0));
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(
        take(&mut app, rows[0]),
        "native grab keeps the button selected when it leaves and returns before UP"
    );
}

#[test]
fn native_window_leave_focus_loss_hidden_and_clipped_rows_cancel_armed_buttons() {
    for cancel in 0..4 {
        let (mut app, window, _, rows) = scene();
        point(&mut app, window, Vec2::new(180.0, 309.0));
        mouse(&mut app, window, ButtonState::Pressed);
        app.update();
        assert!(app.world().get::<ReleaseButton>(rows[0]).unwrap().armed);
        match cancel {
            0 => {
                app.world_mut()
                    .write_message(WindowEvent::CursorLeft(CursorLeft { window }));
            }
            1 => {
                app.world_mut()
                    .write_message(WindowEvent::WindowFocused(WindowFocused {
                        window,
                        focused: false,
                    }));
            }
            2 => {
                app.world_mut()
                    .entity_mut(rows[0])
                    .insert(InheritedVisibility::HIDDEN);
            }
            _ => {
                point(&mut app, window, Vec2::new(180.0, 327.0));
            }
        }
        mouse(&mut app, window, ButtonState::Released);
        app.update();
        assert!(!take(&mut app, rows[0]));
        assert!(!take(&mut app, rows[1]));
        assert!(!app.world().get::<ReleaseButton>(rows[0]).unwrap().armed);
    }
}

#[test]
fn stale_fullscreen_camera_rejects_click_until_target_and_layout_match_window() {
    let (mut app, window, camera, rows) = scene();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set_physical_resolution(1920, 1200);
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(!take(&mut app, rows[0]));
    app.world_mut()
        .get_mut::<Camera>(camera)
        .unwrap()
        .computed
        .target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(1920, 1200),
        scale_factor: 2.0,
    });
    // The camera changes before the PostUpdate layout context is propagated.
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(!take(&mut app, rows[0]));
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(take(&mut app, rows[0]));
}

#[test]
fn multiple_coalesced_button_clicks_keep_native_order_and_duplicates() {
    let (mut app, window, _, rows) = scene();
    for logical in [
        Vec2::new(180.0, 320.0),
        Vec2::new(180.0, 309.0),
        Vec2::new(180.0, 309.0),
    ] {
        point(&mut app, window, logical);
        mouse(&mut app, window, ButtonState::Pressed);
        mouse(&mut app, window, ButtonState::Released);
    }
    app.update();
    assert_eq!(
        app.world_mut().resource_mut::<Releases>().take_clicks(),
        [rows[1], rows[0], rows[0]]
    );
}

#[test]
fn native_combo_list_grabs_whole_list_and_selects_the_release_row() {
    use super::super::{Action, OpponentSlot};
    let (mut app, window, _, rows) = scene();
    let parent = app.world().get::<ChildOf>(rows[0]).unwrap().parent();
    app.world_mut()
        .entity_mut(parent)
        .insert((NativeList(Dropdown::Player(1)), FocusPolicy::Block));
    for (row, opponent) in rows
        .into_iter()
        .zip([OpponentSlot::Medium, OpponentSlot::Hard])
    {
        app.world_mut()
            .entity_mut(row)
            .insert(Action::ChooseOpponent { slot: 1, opponent });
    }
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    point(&mut app, window, Vec2::new(180.0, 320.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert_eq!(
        app.world_mut().resource_mut::<Releases>().take_clicks(),
        [rows[1]]
    );
    // A different pushbutton's grab must not turn into a list selection.
    app.world_mut().entity_mut(rows[0]).insert(Action::Start);
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    point(&mut app, window, Vec2::new(180.0, 320.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<Releases>()
            .take_clicks()
            .is_empty()
    );
}

#[test]
fn native_combo_body_up_and_arrow_pushbutton_have_distinct_grab_contracts() {
    use super::super::{Action, MenuButtonPart};
    let (mut app, window, _, rows) = scene();
    app.world_mut()
        .entity_mut(rows[0])
        .insert(Action::ToggleDropdown(Dropdown::Player(1)));
    app.world_mut().spawn((
        Node::default(),
        MenuButtonPart {
            parent: rows[0],
            images: std::array::from_fn(|_| "VSliderDownButtonEnabled".into()),
        },
        ComputedNode {
            size: Vec2::new(42.0, 28.0),
            inverse_scale_factor: 0.5,
            ..default()
        },
        UiGlobalTransform::from_translation(Vec2::new(495.0, 618.0)),
        InheritedVisibility::VISIBLE,
        ChildOf(rows[0]),
    ));
    app.update();
    app.update();
    // Read-only edit-box input is remapped to GadgetComboBoxInput: UP toggles.
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert_eq!(
        app.world_mut().resource_mut::<Releases>().take_clicks(),
        [rows[0]]
    );
    // The arrow itself is a grabbed pushbutton: releasing over the body rejects it.
    point(&mut app, window, Vec2::new(247.5, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<Releases>()
            .take_clicks()
            .is_empty()
    );
}

#[test]
fn stale_resize_press_cannot_activate_after_layout_settles_on_release() {
    let (mut app, window, camera, rows) = scene();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set_physical_resolution(1920, 1200);
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    app.update();
    app.world_mut()
        .get_mut::<Camera>(camera)
        .unwrap()
        .computed
        .target_info = Some(RenderTargetInfo {
        physical_size: UVec2::new(1920, 1200),
        scale_factor: 2.0,
    });
    app.update();
    app.update();
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(!take(&mut app, rows[0]));
}

#[test]
fn combo_blank_border_down_grabs_whole_list_but_not_a_different_list() {
    use super::super::{Action, OpponentSlot};
    let (mut app, window, camera, rows) = scene();
    let parent = app.world().get::<ChildOf>(rows[0]).unwrap().parent();
    app.world_mut()
        .entity_mut(parent)
        .insert((NativeList(Dropdown::Player(1)), FocusPolicy::Block));
    for (row, opponent) in rows
        .into_iter()
        .zip([OpponentSlot::Medium, OpponentSlot::Hard])
    {
        app.world_mut()
            .entity_mut(row)
            .insert(Action::ChooseOpponent { slot: 1, opponent });
    }
    point(&mut app, window, Vec2::new(101.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    app.update();
    // The visible one-source-pixel border lies outside both inset row nodes.
    assert_eq!(
        *app.world().get::<Interaction>(rows[0]).unwrap(),
        Interaction::None
    );
    point(&mut app, window, Vec2::new(180.0, 320.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert_eq!(
        app.world_mut().resource_mut::<Releases>().take_clicks(),
        [rows[1]]
    );

    add_other_list(&mut app, camera);
    point(&mut app, window, Vec2::new(101.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    app.update();
    // A different visible combo cannot steal the first native list's grab.
    point(&mut app, window, Vec2::new(480.0, 320.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<Releases>()
            .take_clicks()
            .is_empty()
    );
}

#[test]
fn foreign_owned_map_row_does_not_dispatch_a_duplicate_shared_release() {
    let (mut app, window, _, rows) = scene();
    app.world_mut()
        .entity_mut(rows[0])
        .insert(super::super::Action::MapRow(0));
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<Releases>()
            .take_clicks()
            .is_empty()
    );
}

#[test]
fn captured_motion_outside_the_physical_window_cannot_release_an_offscreen_button() {
    let (mut app, window, _, rows) = scene();
    point(&mut app, window, Vec2::new(180.0, 309.0));
    mouse(&mut app, window, ButtonState::Pressed);
    app.update();
    let parent = app.world().get::<ChildOf>(rows[0]).unwrap().parent();
    app.world_mut()
        .entity_mut(parent)
        .insert(UiGlobalTransform::from_translation(Vec2::new(0.0, 624.0)));
    app.world_mut()
        .entity_mut(rows[0])
        .insert(UiGlobalTransform::from_translation(Vec2::new(0.0, 618.0)));
    point(&mut app, window, Vec2::new(-10.0, 309.0));
    mouse(&mut app, window, ButtonState::Released);
    app.update();
    assert!(!take(&mut app, rows[0]));
}

fn add_other_list(app: &mut App, camera: Entity) {
    use super::super::{Action, OpponentSlot};
    let other = app
        .world_mut()
        .spawn((
            Node {
                overflow: Overflow::clip(),
                ..default()
            },
            NativeList(Dropdown::Player(2)),
            FocusPolicy::Block,
            UiTargetCamera(camera),
            InheritedVisibility::VISIBLE,
            ComputedNode {
                size: Vec2::new(320.0, 48.0),
                inverse_scale_factor: 0.5,
                ..default()
            },
            UiGlobalTransform::from_translation(Vec2::new(960.0, 624.0)),
        ))
        .id();
    let other_row = app
        .world_mut()
        .spawn((
            Button,
            ReleaseButton { armed: false },
            Action::ChooseOpponent {
                slot: 2,
                opponent: OpponentSlot::Hard,
            },
            InheritedVisibility::VISIBLE,
            ComputedNode {
                size: Vec2::new(312.0, 28.0),
                inverse_scale_factor: 0.5,
                ..default()
            },
            UiGlobalTransform::from_translation(Vec2::new(960.0, 646.0)),
            ChildOf(other),
        ))
        .id();
    {
        let mut stack = app.world_mut().resource_mut::<UiStack>();
        stack.uinodes.extend([other, other_row]);
        stack.partition = std::iter::once(0..stack.uinodes.len()).collect();
    }
    app.update();
    app.update();
}

#[test]
fn arrow_navigation_owns_highlight_until_the_stationary_pointer_moves_or_clicks() {
    let (mut app, window, _, _) = scene();
    let row = Vec2::new(18., 18.);
    point(&mut app, window, row);
    let arrow = || {
        WindowEvent::KeyboardInput(bevy::input::keyboard::KeyboardInput {
            window,
            key_code: KeyCode::ArrowDown,
            logical_key: bevy::input::keyboard::Key::ArrowDown,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
        })
    };
    app.world_mut().write_message(arrow());
    point(&mut app, window, row);
    app.update();
    assert!(!app.world().resource::<Releases>().pointer_highlights());
    point(&mut app, window, row + Vec2::Y);
    app.update();
    assert!(app.world().resource::<Releases>().pointer_highlights());
    app.world_mut().write_message(arrow());
    mouse(&mut app, window, ButtonState::Pressed);
    app.update();
    assert!(app.world().resource::<Releases>().pointer_highlights());
}
