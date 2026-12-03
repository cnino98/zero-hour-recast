//! Native selected-row semantics and Bevy's physical-pixel focus contract.
use super::{Action, Dropdown, Menu, OpponentSlot};
use crate::playtest_ui::{NativeList, ReleaseButton, menu::Page, release_input};
use bevy::{
    app::HierarchyPropagatePlugin,
    camera::{ComputedCameraValues, RenderTargetInfo},
    input::{
        ButtonState,
        mouse::{MouseButtonInput, mouse_button_input_system},
        touch::Touches,
    },
    prelude::*,
    ui::{
        ComputedUiRenderTargetInfo, ComputedUiTargetCamera, FocusPolicy, UiStack, ui_focus_system,
    },
    window::{CursorMoved, PrimaryWindow, WindowEvent, WindowResolution},
};

fn menu() -> Menu {
    Menu {
        page: Page::Skirmish,
        options_open: false,
        factions: vec![None; 2],
        opponents: vec![OpponentSlot::Open, OpponentSlot::Medium],
        teams: vec![None; 2],
        colors: vec![None; 2],
        starts: vec![None; 2],
        starting_cash: 10_000,
        superweapon_restricted: false,
        game_speed: 30,
        open: Some(Dropdown::Player(1)),
        confirmation: None,
        capacity: 2,
    }
}

fn focus_scene() -> (App, Entity, Entity, Entity, [Entity; 2]) {
    let mut app = App::new();
    app.init_resource::<UiScale>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Touches>()
        .init_resource::<release_input::Releases>()
        .add_message::<MouseButtonInput>()
        .add_message::<WindowEvent>()
        .add_plugins((
            HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
            HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
        ))
        .add_systems(Update, bevy::ui::update::propagate_ui_target_cameras)
        .add_systems(
            PreUpdate,
            (
                mouse_button_input_system,
                ui_focus_system,
                release_input::collect,
            )
                .chain(),
        );
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let camera = app.world_mut().spawn(Camera::default()).id();
    let parent = app
        .world_mut()
        .spawn((
            Node {
                overflow: Overflow::clip(),
                ..default()
            },
            UiTargetCamera(camera),
            NativeList(Dropdown::Player(1)),
            FocusPolicy::Block,
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let rows = [OpponentSlot::Medium, OpponentSlot::Hard].map(|opponent| {
        app.world_mut()
            .spawn((
                Button,
                ReleaseButton { armed: false },
                Action::ChooseOpponent { slot: 1, opponent },
                Node::default(),
                InheritedVisibility::VISIBLE,
                ChildOf(parent),
            ))
            .id()
    });
    app.insert_resource(UiStack {
        partition: std::iter::once(0..3).collect(),
        uinodes: vec![parent, rows[0], rows[1]],
    });
    (app, window, camera, parent, rows)
}

fn resize_focus_scene(
    app: &mut App,
    window: Entity,
    camera: Entity,
    parent: Entity,
    rows: [Entity; 2],
    size: UVec2,
    dpi: f32,
) {
    let mut resolution = WindowResolution::new(size.x, size.y);
    resolution.set_scale_factor(dpi);
    resolution.set_physical_resolution(size.x, size.y);
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution = resolution;
    app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
        target_info: Some(RenderTargetInfo {
            physical_size: size,
            scale_factor: dpi,
        }),
        ..default()
    };
    let scale = size.as_vec2() / Vec2::new(800.0, 600.0);
    // Use the post-layout geometry shared by rendering and ui_focus_system.
    // The last row is partially clipped, as at a fullscreen viewport edge.
    for (entity, area) in [
        (parent, Rect::new(100.0, 300.0, 260.0, 324.0)),
        (rows[0], Rect::new(102.0, 302.0, 258.0, 316.0)),
        (rows[1], Rect::new(102.0, 316.0, 258.0, 330.0)),
    ] {
        app.world_mut().entity_mut(entity).insert((
            ComputedNode {
                size: area.size() * scale,
                inverse_scale_factor: 1.0 / dpi,
                ..default()
            },
            UiGlobalTransform::from_translation(area.center() * scale),
        ));
    }
    // Camera-target propagation precedes the next input frame in the app.
    app.update();
    app.update();
}

#[test]
fn fullscreen_difficulty_focus_uses_physical_geometry_after_dpi_and_size_changes() {
    let (mut app, window, camera, parent, rows) = focus_scene();
    let mut menu = menu();
    for (width, height, dpi) in [
        (800, 600, 1.0),
        (1600, 1200, 2.0),
        (2880, 1800, 2.0),
        (1280, 800, 1.0),
        (800, 600, 2.0),
    ] {
        let size = UVec2::new(width, height);
        resize_focus_scene(&mut app, window, camera, parent, rows, size, dpi);
        let scale = size.as_vec2() / Vec2::new(800.0, 600.0);
        for (source, expected) in [
            (Vec2::new(180.0, 309.0), Some(0)),
            (Vec2::new(180.0, 320.0), Some(1)),
            (Vec2::new(180.0, 327.0), None),
        ] {
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .set_cursor_position(Some(source * scale / dpi));
            app.update();
            for (index, row) in rows.into_iter().enumerate() {
                assert_eq!(
                    *app.world().get::<Interaction>(row).unwrap(),
                    if expected == Some(index) {
                        Interaction::Hovered
                    } else {
                        Interaction::None
                    },
                );
            }
            // SH W3DListBox draws selectPos; mouse-enter only hilites the list.
            assert!(menu.selected(&Action::ChooseOpponent {
                slot: 1,
                opponent: OpponentSlot::Medium
            }));
            assert!(!menu.selected(&Action::ChooseOpponent {
                slot: 1,
                opponent: OpponentSlot::Hard
            }));
        }
        choose_hard(
            &mut app,
            window,
            rows[1],
            Vec2::new(180.0, 320.0) * scale / dpi,
            &mut menu,
        );
        menu.opponents[1] = OpponentSlot::Medium;
        menu.open = Some(Dropdown::Player(1));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
    }
}

fn choose_hard(app: &mut App, window: Entity, row: Entity, point: Vec2, menu: &mut Menu) {
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .set_cursor_position(Some(point));
    app.world_mut()
        .write_message(WindowEvent::CursorMoved(CursorMoved {
            window,
            position: point,
            delta: None,
        }));
    let press = MouseButtonInput {
        window,
        button: MouseButton::Left,
        state: ButtonState::Pressed,
    };
    app.world_mut().write_message(press);
    app.world_mut()
        .write_message(WindowEvent::MouseButtonInput(press));
    app.update();
    assert_eq!(
        *app.world().get::<Interaction>(row).unwrap(),
        Interaction::Pressed
    );
    assert!(
        app.world_mut()
            .resource_mut::<release_input::Releases>()
            .take_clicks()
            .is_empty()
    );
    let release = MouseButtonInput {
        state: ButtonState::Released,
        ..press
    };
    app.world_mut().write_message(release);
    app.world_mut()
        .write_message(WindowEvent::MouseButtonInput(release));
    app.update();
    assert_eq!(
        app.world_mut()
            .resource_mut::<release_input::Releases>()
            .take_clicks(),
        [row]
    );
    let action = app.world().get::<Action>(row).unwrap();
    assert!(super::super::activate_setup(action, menu));
    assert!(menu.opponents[1] == OpponentSlot::Hard);
    assert!(menu.open.is_none());
}

#[test]
fn first_combo_selection_hides_list_before_a_later_coalesced_row_release() {
    let (mut app, window, camera, parent, rows) = focus_scene();
    resize_focus_scene(
        &mut app,
        window,
        camera,
        parent,
        rows,
        UVec2::new(800, 600),
        1.0,
    );
    let mut menu = menu();
    menu.opponents[1] = OpponentSlot::Easy;
    for point in [Vec2::new(180.0, 309.0), Vec2::new(180.0, 320.0)] {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(point));
        app.world_mut()
            .write_message(WindowEvent::CursorMoved(CursorMoved {
                window,
                position: point,
                delta: None,
            }));
        for state in [ButtonState::Pressed, ButtonState::Released] {
            let event = MouseButtonInput {
                window,
                button: MouseButton::Left,
                state,
            };
            app.world_mut()
                .write_message(WindowEvent::MouseButtonInput(event));
            app.world_mut().write_message(event);
        }
    }
    app.update();
    let clicks = app
        .world_mut()
        .resource_mut::<release_input::Releases>()
        .take_clicks();
    assert_eq!(clicks, rows);
    let mut dispatched = 0;
    for entity in clicks {
        let action = app.world().get::<Action>(entity).unwrap();
        if crate::playtest_ui::menu_action_allowed(&menu, action) {
            assert!(super::super::activate_setup(action, &mut menu));
            dispatched += 1;
        }
    }
    assert_eq!(dispatched, 1);
    assert!(menu.opponents[1] == OpponentSlot::Medium);
    assert!(menu.open.is_none());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_ui/menu/skirmish/dropdown_tests/installed_items.rs"
));

#[test]
fn all_ai_setup_uses_every_map_slot_and_preserves_human_selections() {
    for capacity in [2, 8] {
        let mut menu = menu();
        menu.capacity = capacity;
        menu.factions.resize(capacity, None);
        menu.opponents.resize(capacity, OpponentSlot::Hard);
        menu.teams.resize(capacity, None);
        menu.colors.resize(capacity, None);
        menu.starts.resize(capacity, None);
        menu.colors[0] = Some(0);
        menu.starts[0] = Some(0);
        for difficulty in [OpponentSlot::Easy, OpponentSlot::Medium, OpponentSlot::Hard] {
            assert!(super::super::activate_setup(
                &Action::ChooseOpponent {
                    slot: 0,
                    opponent: difficulty
                },
                &mut menu
            ));
            let configuration = menu.configuration(
                42,
                vec![
                    generals_sim::skirmish::Faction::Usa,
                    generals_sim::skirmish::Faction::China,
                    generals_sim::skirmish::Faction::Gla,
                ],
            );
            assert_eq!(configuration.slots.len(), capacity);
            assert!(
                configuration
                    .slots
                    .iter()
                    .all(|slot| slot.occupied && slot.difficulty.is_some())
            );
            assert!(matches!(
                (configuration.slots[0].difficulty, difficulty),
                (
                    Some(generals_sim::skirmish::OpponentDifficulty::Easy),
                    OpponentSlot::Easy
                ) | (
                    Some(generals_sim::skirmish::OpponentDifficulty::Normal),
                    OpponentSlot::Medium
                ) | (
                    Some(generals_sim::skirmish::OpponentDifficulty::Hard),
                    OpponentSlot::Hard
                )
            ));
        }
        super::super::activate_setup(
            &Action::ChooseOpponent {
                slot: 0,
                opponent: OpponentSlot::Open,
            },
            &mut menu,
        );
        let configuration = menu.configuration(
            42,
            vec![
                generals_sim::skirmish::Faction::Usa,
                generals_sim::skirmish::Faction::China,
                generals_sim::skirmish::Faction::Gla,
            ],
        );
        assert!(configuration.slots[0].occupied && configuration.slots[0].difficulty.is_none());
        assert_eq!(configuration.slots[0].color, Some(0));
        assert_eq!(configuration.slots[0].start, Some(0));
        super::super::activate_setup(
            &Action::ChooseOpponent {
                slot: 0,
                opponent: OpponentSlot::Closed,
            },
            &mut menu,
        );
        assert!(menu.opponents[0] == OpponentSlot::Open);
    }
}

#[test]
fn source_lobby_slots_are_independent_of_map_starts_and_reject_only_excess_active_count() {
    let mut menu = menu();
    menu.factions.resize(8, None);
    menu.opponents.resize(8, OpponentSlot::Open);
    menu.teams.resize(8, None);
    menu.colors.resize(8, None);
    menu.starts.resize(8, None);
    menu.opponents[1] = OpponentSlot::Open;
    assert!(menu.enabled(Dropdown::Player(7)));
    assert!(!menu.enabled(Dropdown::Faction(7)));
    assert!(super::super::activate_setup(
        &Action::ChooseOpponent {
            slot: 7,
            opponent: OpponentSlot::Hard
        },
        &mut menu,
    ));
    assert!(menu.enabled(Dropdown::Faction(7)));
    menu.factions[7] = Some(generals_sim::skirmish::Faction::Gla);
    menu.colors[7] = Some(3);
    menu.teams[7] = Some(1);
    assert!(!menu.color_available(0, Some(3)));
    menu.cycle_start(0);
    menu.cycle_start(1);
    assert_eq!(menu.starts[0], Some(0));
    assert_eq!(menu.starts[7], Some(1));
    assert!(!super::super::activate_setup(&Action::Start, &mut menu));
    let configuration = menu.configuration(
        42,
        vec![
            generals_sim::skirmish::Faction::Usa,
            generals_sim::skirmish::Faction::China,
            generals_sim::skirmish::Faction::Gla,
        ],
    );
    assert_eq!(configuration.slots.len(), 8);
    assert!(configuration.slots[7].occupied);
    assert!(matches!(
        configuration.slots[7].faction,
        Some(generals_sim::skirmish::Faction::Gla)
    ));
    assert_eq!(configuration.slots[7].color, Some(3));
    assert_eq!(configuration.slots[7].team, Some(1));
    assert_eq!(configuration.slots[7].start, Some(1));
    menu.opponents[3] = OpponentSlot::Easy;
    assert!(super::super::activate_setup(&Action::Start, &mut menu));
    assert!(menu.confirmation == Some(super::super::Confirmation::TooManyPlayers));
    assert!(menu.opponents[7] == OpponentSlot::Hard);
    assert_eq!(menu.starts[7], Some(1));
    assert!(!crate::playtest_ui::menu_action_allowed(
        &menu,
        &Action::Start
    ));
    assert!(crate::playtest_ui::menu_action_allowed(
        &menu,
        &Action::CancelConfirmation
    ));
}
