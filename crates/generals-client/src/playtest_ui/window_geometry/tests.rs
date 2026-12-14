use super::*;
use bevy::{
    app::{HierarchyPropagatePlugin, PropagateSet, TaskPoolPlugin},
    camera::{ComputedCameraValues, RenderTargetInfo},
    text::FontCx,
    ui::{ui_layout_system, ui_surface::UiSurface, update::propagate_ui_target_cameras},
    window::WindowResolution,
};

#[test]
fn source_wnd_scales_endpoints_before_subtracting_size() {
    let source = Rect::new(196.0, 112.0, 280.0, 136.0);
    for (render, expected) in [
        (
            Vec2::new(3600.0, 2260.0),
            Rect::new(882.0, 421.0, 1260.0, 512.0),
        ),
        (
            Vec2::new(853.0, 479.0),
            Rect::new(208.0, 89.0, 298.0, 108.0),
        ),
        (
            Vec2::new(1280.0, 800.0),
            Rect::new(313.0, 149.0, 448.0, 181.0),
        ),
        (
            Vec2::new(1920.0, 1080.0),
            Rect::new(470.0, 201.0, 672.0, 244.0),
        ),
    ] {
        assert_eq!(render_rect(source, render), expected);
    }
}

pub fn scene() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
        HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
    ))
    .init_resource::<UiScale>()
    .init_resource::<UiSurface>()
    .init_resource::<FontCx>()
    .add_systems(
        PostUpdate,
        (update, propagate_ui_target_cameras, ui_layout_system).chain(),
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
    (app, window, camera)
}

#[test]
fn color_window_actual_layout_keeps_native_edges_across_resize_and_dpi() {
    let (mut app, window, camera) = scene();
    let source = Rect::new(196.0, 112.0, 280.0, 136.0);
    let control = app
        .world_mut()
        .spawn((
            WindowRect(source),
            WindowBorder,
            super::super::at(source),
            UiTargetCamera(camera),
        ))
        .id();
    for (width, height, dpi, expected) in [
        (3600, 2260, 2.0, Rect::new(882.0, 421.0, 1260.0, 512.0)),
        (853, 479, 1.25, Rect::new(208.0, 89.0, 298.0, 108.0)),
        (1280, 800, 1.0, Rect::new(313.0, 149.0, 448.0, 181.0)),
        (1920, 1080, 1.5, Rect::new(470.0, 201.0, 672.0, 244.0)),
        (3600, 2260, 1.0, Rect::new(882.0, 421.0, 1260.0, 512.0)),
    ] {
        let mut resolution = WindowResolution::new(width, height);
        resolution.set_scale_factor(dpi);
        resolution.set_physical_resolution(width, height);
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .resolution = resolution;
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
        assert_eq!(node.border(), BorderRect::all(1.0));
        let transform = app.world().get::<UiGlobalTransform>(control).unwrap();
        assert_eq!(
            Rect::from_center_size(transform.translation, node.size()),
            expected
        );
    }
}
