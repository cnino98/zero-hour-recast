//! Input points are independently specified source pixel corners, not queried node centers.
use super::*;
use crate::playtest_ui::{Action, ReleaseButton, release_input};
use bevy::{
    camera::{ComputedCameraValues, RenderTargetInfo},
    input::{ButtonState, InputPlugin, InputSystems},
    ui::{UiStack, UiSystems, ui_focus_system},
    window::{WindowPlugin, WindowResolution},
};

#[test]
fn physical_pixel_corners_hit_the_rendered_wnd_after_resize_and_dpi_changes() {
    let (mut app, window, camera) = super::tests::scene();
    app.add_plugins((
        InputPlugin,
        WindowPlugin {
            primary_window: None,
            ..default()
        },
    ))
    .init_resource::<release_input::Releases>()
    .add_systems(
        PreUpdate,
        (
            ui_focus_system.in_set(UiSystems::Focus).after(InputSystems),
            release_input::collect.after(UiSystems::Focus),
        ),
    );
    let control = app
        .world_mut()
        .spawn((
            Button,
            Action::Start,
            ReleaseButton { armed: false },
            InheritedVisibility::VISIBLE,
            WindowRect(Rect::new(196.0, 112.0, 280.0, 136.0)),
            crate::playtest_ui::at(Rect::new(196.0, 112.0, 280.0, 136.0)),
            UiTargetCamera(camera),
        ))
        .id();
    app.insert_resource(UiStack {
        partition: std::iter::once(0..1).collect(),
        uinodes: vec![control],
    });
    for (width, height, dpi, pixels) in [
        (3600, 2260, 2.0, Rect::new(882.0, 421.0, 1260.0, 512.0)),
        (853, 479, 1.25, Rect::new(208.0, 89.0, 298.0, 108.0)),
        (1280, 800, 1.0, Rect::new(313.0, 149.0, 448.0, 181.0)),
        (1920, 1080, 1.5, Rect::new(470.0, 201.0, 672.0, 244.0)),
        (3600, 2260, 1.0, Rect::new(882.0, 421.0, 1260.0, 512.0)),
    ] {
        let mut resolution = WindowResolution::new(width, height);
        resolution.set_scale_factor(dpi);
        resolution.set_physical_resolution(width, height);
        {
            let mut view = app.world_mut().get_mut::<Window>(window).unwrap();
            view.resolution = resolution;
            view.focused = true;
        }
        app.world_mut().get_mut::<Camera>(camera).unwrap().computed = ComputedCameraValues {
            target_info: Some(RenderTargetInfo {
                physical_size: UVec2::new(width, height),
                scale_factor: dpi,
            }),
            ..default()
        };
        app.update();
        app.update();
        let node = app.world().get::<ComputedNode>(control).unwrap();
        let transform = app.world().get::<UiGlobalTransform>(control).unwrap();
        assert_eq!(
            Rect::from_center_size(transform.translation, node.size()),
            pixels
        );
        for x in [pixels.min.x + 0.5, pixels.center().x, pixels.max.x - 0.5] {
            for y in [pixels.min.y + 0.5, pixels.center().y, pixels.max.y - 0.5] {
                click(&mut app, window, control, Vec2::new(x, y), dpi, true);
            }
        }
        for point in [
            Vec2::new(pixels.min.x - 0.5, pixels.center().y),
            Vec2::new(pixels.max.x + 0.5, pixels.center().y),
            Vec2::new(pixels.center().x, pixels.min.y - 0.5),
            Vec2::new(pixels.center().x, pixels.max.y + 0.5),
        ] {
            click(&mut app, window, control, point, dpi, false);
        }
    }
}

fn click(app: &mut App, window: Entity, control: Entity, physical: Vec2, dpi: f32, inside: bool) {
    // This reproduces bevy_winit's conversion from backend physical pixels.
    release_input::tests::point(app, window, physical / dpi);
    release_input::tests::mouse(app, window, ButtonState::Pressed);
    release_input::tests::mouse(app, window, ButtonState::Released);
    app.update();
    let clicks = app
        .world_mut()
        .resource_mut::<release_input::Releases>()
        .take_clicks();
    assert_eq!(
        clicks,
        if inside { vec![control] } else { vec![] },
        "physical={physical:?}, dpi={dpi}"
    );
    assert_eq!(
        *app.world().get::<Interaction>(control).unwrap(),
        if inside {
            Interaction::Pressed
        } else {
            Interaction::None
        }
    );
}
