//! Actual Bevy layout/focus contract, independent of installed game assets.
use super::*;
use bevy::{
    app::{HierarchyPropagatePlugin, PropagateSet, TaskPoolPlugin},
    camera::{ComputedCameraValues, RenderTargetInfo},
    ecs::system::RunSystemOnce,
    input::touch::Touches,
    text::FontCx,
    ui::{
        ComputedUiRenderTargetInfo, ComputedUiTargetCamera, UiStack, ui_focus_system,
        ui_layout_system, ui_surface::UiSurface, update::propagate_ui_target_cameras,
    },
    window::WindowResolution,
};
use generals_sim::skirmish::Faction;

fn menu() -> Menu {
    Menu {
        page: crate::playtest_ui::menu::Page::Skirmish,
        options_open: false,
        factions: vec![None; 2],
        opponents: vec![crate::playtest_ui::OpponentSlot::Open; 2],
        teams: vec![None; 2],
        colors: vec![None; 2],
        starts: vec![None; 2],
        starting_cash: 10_000,
        superweapon_restricted: false,
        game_speed: 30,
        open: Some(Dropdown::Faction(0)),
        confirmation: None,
        capacity: 2,
    }
}

fn update(app: &mut App) {
    app.world_mut()
        .run_system_once(|mut lists: Lists, buttons: Res<ButtonInput<MouseButton>>| {
            lists.update(&menu(), &buttons);
        })
        .unwrap();
}

fn scene() -> (App, Entity, Entity, Entity, Vec<Entity>) {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
        HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
    ))
    .init_resource::<UiScale>()
    .init_resource::<UiSurface>()
    .init_resource::<FontCx>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<Touches>()
    .add_systems(
        PostUpdate,
        (propagate_ui_target_cameras, ui_layout_system).chain(),
    )
    .configure_sets(
        PostUpdate,
        PropagateSet::<ComputedUiTargetCamera>::default()
            .after(propagate_ui_target_cameras)
            .before(ui_layout_system),
    )
    .configure_sets(
        PostUpdate,
        PropagateSet::<ComputedUiRenderTargetInfo>::default()
            .after(propagate_ui_target_cameras)
            .before(ui_layout_system),
    );
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    let camera = app.world_mut().spawn(Camera::default()).id();
    let area = Rect::new(283.0, 136.0, 491.0, 136.0);
    let list = app
        .world_mut()
        .spawn((
            List {
                slot: 0,
                area,
                count: 13,
                visible: 5,
                first: 8,
                drag: None,
            },
            at(area),
            UiTargetCamera(camera),
            FocusPolicy::Block,
            InheritedVisibility::VISIBLE,
        ))
        .id();
    let rows: Vec<_> = (0..13)
        .map(|index| {
            app.world_mut()
                .spawn((
                    Row { list, index },
                    Button,
                    Action::ChooseFaction {
                        slot: 0,
                        faction: Some(Faction::GlaStealth),
                    },
                    Node::default(),
                    UiTargetCamera(camera),
                    InheritedVisibility::VISIBLE,
                ))
                .id()
        })
        .collect();
    for &row in &rows {
        app.world_mut()
            .spawn((Node::default(), TextLayoutInfo::default(), ChildOf(row)));
    }
    app.insert_resource(UiStack {
        partition: std::iter::once(0..14).collect(),
        uinodes: std::iter::once(list).chain(rows.iter().copied()).collect(),
    });
    (app, window, camera, list, rows)
}

#[test]
fn last_general_has_five_row_viewport_and_exact_physical_focus_boundary() {
    let (mut app, window, camera, list, rows) = scene();
    let thumb = app
        .world_mut()
        .spawn((
            ScrollPart {
                list,
                part: Part::Thumb,
            },
            Button,
            ReleaseButton { armed: false },
            part_image(Part::Thumb, ImageNode::default()),
            UiTargetCamera(camera),
        ))
        .id();
    for (width, height, dpi) in [
        (800, 600, 1.0),
        (1280, 800, 2.0),
        (853, 479, 1.25),
        (2880, 1800, 2.0),
    ] {
        let size = UVec2::new(width, height);
        let mut resolution = WindowResolution::new(width, height);
        resolution.set_scale_factor(dpi);
        resolution.set_physical_resolution(width, height);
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
        // The text-consumer input is a 15 physical-pixel measured line, not
        // a claim about GDI font rasterization. Layout/focus below run in Bevy.
        for mut text in app
            .world_mut()
            .query::<&mut TextLayoutInfo>()
            .iter_mut(app.world_mut())
        {
            text.size = Vec2::new(40.0, 15.0) / dpi;
        }
        app.update();
        app.update();
        update(&mut app);
        app.update();
        app.update();
        assert_eq!(
            rows.iter()
                .filter(|&&row| app.world().get::<Node>(row).unwrap().display != Display::None)
                .count(),
            5
        );
        assert!(
            rows[..8]
                .iter()
                .all(|&row| app.world().get::<ComputedNode>(row).unwrap().size() == Vec2::ZERO)
        );
        let node = app.world().get::<ComputedNode>(rows[12]).unwrap();
        let transform = app.world().get::<UiGlobalTransform>(rows[12]).unwrap();
        let actual = Rect::from_center_size(transform.translation, node.size());
        let scale = size.as_vec2() / Vec2::new(800.0, 600.0);
        let expected = Rect::from_corners(
            Vec2::new(283.0, 136.0) * scale + Vec2::new(2.0, 66.0),
            Vec2::new(491.0, 136.0) * scale + Vec2::new(-25.0, 82.0),
        );
        for (actual, expected) in [actual.min.x, actual.min.y, actual.max.x, actual.max.y]
            .into_iter()
            .zip([
                expected.min.x,
                expected.min.y,
                expected.max.x,
                expected.max.y,
            ])
        {
            assert!((actual - expected).abs() <= 1.0);
        }
        // Fifteen-pixel native text cells advance by16; popup sizing independently
        // reserves17 per MAXDISPLAY row plus4 border pixels.
        assert_eq!(node.size().y.to_bits(), 16.0_f32.to_bits());
        assert_eq!(
            app.world()
                .get::<ComputedNode>(list)
                .unwrap()
                .size()
                .y
                .to_bits(),
            89.0_f32.to_bits()
        );
        assert_thumb_endpoints(&mut app, list, thumb, scale);
        // Half a physical pixel either side of the rendered bottom boundary.
        for (y, hovered) in [(actual.max.y - 0.5, true), (actual.max.y + 0.5, false)] {
            app.world_mut()
                .get_mut::<Window>(window)
                .unwrap()
                .set_physical_cursor_position(Some(Vec2::new(actual.center().x, y).as_dvec2()));
            app.world_mut().run_system_once(ui_focus_system).unwrap();
            assert_eq!(
                *app.world().get::<Interaction>(rows[12]).unwrap() == Interaction::Hovered,
                hovered
            );
        }
    }
}

#[test]
fn scroll_cap_commits_only_owned_inside_release_and_cancels_on_dpi_change() {
    use bevy::{
        input::{ButtonState, mouse::MouseButtonInput},
        window::{CursorMoved, WindowEvent},
    };
    let (mut app, window, camera, list, _) = scene();
    app.init_resource::<release_input::Releases>()
        .add_message::<WindowEvent>();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution = WindowResolution::new(800, 600);
    app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
        target_info: Some(RenderTargetInfo {
            physical_size: UVec2::new(800, 600),
            scale_factor: 1.0,
        }),
        ..default()
    };
    for mut text in app
        .world_mut()
        .query::<&mut TextLayoutInfo>()
        .iter_mut(app.world_mut())
    {
        text.size = Vec2::new(40.0, 15.0);
    }
    let cap = app
        .world_mut()
        .spawn((
            ScrollPart {
                list,
                part: Part::Up,
            },
            Button,
            ReleaseButton { armed: false },
            FocusPolicy::Block,
            ImageNode::default(),
            UiTargetCamera(camera),
            InheritedVisibility::VISIBLE,
        ))
        .id();
    app.world_mut().resource_mut::<UiStack>().uinodes.push(cap);
    app.world_mut().resource_mut::<UiStack>().partition = std::iter::once(0..15).collect();
    app.update();
    app.update();
    update(&mut app);
    app.update();
    app.update();
    let edge = |app: &mut App, point: Vec2, state| {
        let dpi = app.world().get::<Window>(window).unwrap().scale_factor();
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_physical_cursor_position(Some(point.as_dvec2()));
        app.world_mut()
            .write_message(WindowEvent::CursorMoved(CursorMoved {
                window,
                position: point / dpi,
                delta: None,
            }));
        app.world_mut()
            .write_message(WindowEvent::MouseButtonInput(MouseButtonInput {
                window,
                button: MouseButton::Left,
                state,
            }));
        app.world_mut()
            .run_system_once(release_input::collect)
            .unwrap();
        // The preceding Action consumer must leave this independent gadget's
        // release intact. Frame cleanup remains owned by collect().
        assert!(
            app.world_mut()
                .resource_mut::<release_input::Releases>()
                .take_clicks_for(|_| false)
                .is_empty()
        );
        app.world_mut()
            .resource_mut::<Messages<WindowEvent>>()
            .clear();
        update(app);
    };
    let inside = Vec2::new(478.0, 149.0);
    edge(&mut app, inside, ButtonState::Pressed);
    assert_eq!(app.world().get::<List>(list).unwrap().first, 8);
    edge(&mut app, Vec2::new(500.0, 149.0), ButtonState::Released);
    assert_eq!(app.world().get::<List>(list).unwrap().first, 8);
    edge(&mut app, inside, ButtonState::Pressed);
    edge(&mut app, inside, ButtonState::Released);
    assert_eq!(app.world().get::<List>(list).unwrap().first, 7);
    edge(&mut app, inside, ButtonState::Pressed);
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set_scale_factor(2.0);
    edge(&mut app, inside, ButtonState::Released);
    assert_eq!(app.world().get::<List>(list).unwrap().first, 7);
    assert!(!app.world().get::<ReleaseButton>(cap).unwrap().armed);
}

#[test]
fn scrollbar_native_caps_and_thumb_reach_both_ends() {
    let area = Rect::new(20.0, 30.0, 420.0, 178.0);
    let [up, down, track, thumb] = scroll_rects(area, 0, 8);
    assert_eq!(up.size(), Vec2::new(21.0, 22.0));
    assert_eq!(down.size(), Vec2::new(21.0, 22.0));
    assert_eq!(track, Rect::new(397.0, 55.0, 418.0, 153.0));
    assert_eq!(thumb, Rect::new(397.0, 55.0, 418.0, 71.0));
    assert_eq!(
        scroll_rects(area, 8, 8)[3],
        Rect::new(397.0, 137.0, 418.0, 153.0)
    );
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_ui/menu/skirmish/faction_list/tests/installed_items.rs"
));

fn assert_thumb_endpoints(app: &mut App, list: Entity, thumb: Entity, scale: Vec2) {
    // Native list resizing makes the authored 21x22 thumb image fill a
    // 21x16 quad. Existing radar extraction tests cover Stretch vs Auto.
    assert!(matches!(
        app.world().get::<ImageNode>(thumb).unwrap().image_mode,
        NodeImageMode::Stretch
    ));
    let source_top = 136.0 * scale.y;
    for (first, top, bottom) in [(0, 25.0, 41.0), (8, 48.0, 64.0)] {
        app.world_mut().get_mut::<List>(list).unwrap().first = first;
        update(app);
        app.update();
        app.update();
        let geometry = app.world().get::<ComputedNode>(thumb).unwrap();
        let transform = app.world().get::<UiGlobalTransform>(thumb).unwrap();
        let bounds = Rect::from_center_size(transform.translation, geometry.size());
        assert_eq!(geometry.size(), Vec2::new(21.0, 16.0));
        assert!((bounds.min.y - (source_top + top)).abs() <= 1.0);
        assert!((bounds.max.y - (source_top + bottom)).abs() <= 1.0);
    }
}
