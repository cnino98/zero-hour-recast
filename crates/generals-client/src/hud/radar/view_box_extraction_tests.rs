//! Exercise Bevy's real image extraction, not only the requested UI rectangles.
use super::*;
use bevy::{
    app::{HierarchyPropagatePlugin, PropagateSet, TaskPoolPlugin},
    camera::{ComputedCameraValues, RenderTargetInfo},
    ecs::system::RunSystemOnce,
    render::{MainWorld, sync_world::RenderEntity},
    text::FontCx,
    ui::{
        ComputedStackIndex, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, ui_layout_system,
        ui_surface::UiSurface, update::propagate_ui_target_cameras,
        widget::update_image_content_size_system,
    },
    ui_render::{ExtractedUiItem, ExtractedUiNodes, extract_uinode_images},
};

fn strip_scene(dpi: f32) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
        HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
    ))
    .init_resource::<UiScale>()
    .init_resource::<UiSurface>()
    .init_resource::<FontCx>()
    .init_resource::<Assets<Image>>()
    .init_resource::<Assets<TextureAtlasLayout>>()
    .add_systems(
        PostUpdate,
        (
            propagate_ui_target_cameras,
            update_image_content_size_system,
            ui_layout_system,
        )
            .chain(),
    )
    .configure_sets(
        PostUpdate,
        PropagateSet::<ComputedUiTargetCamera>::default()
            .after(propagate_ui_target_cameras)
            .before(update_image_content_size_system),
    )
    .configure_sets(
        PostUpdate,
        PropagateSet::<ComputedUiRenderTargetInfo>::default()
            .after(propagate_ui_target_cameras)
            .before(update_image_content_size_system),
    );
    let camera = app
        .world_mut()
        .spawn(Camera {
            computed: ComputedCameraValues {
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1280, 800),
                    scale_factor: dpi,
                }),
                ..default()
            },
            ..default()
        })
        .id();
    app.world_mut()
        .run_system_once(
            |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                setup(&mut commands, &mut images);
            },
        )
        .unwrap();
    let mut query = app.world_mut().query::<(Entity, &Edge)>();
    let edges: Vec<_> = query
        .iter(app.world())
        .map(|(entity, edge)| (entity, edge.0))
        .collect();
    for (entity, index) in edges {
        app.world_mut().entity_mut(entity).insert((
            UiTargetCamera(camera),
            ComputedStackIndex::default(),
            InheritedVisibility::VISIBLE,
            rect_node(Rect::from_center_size(
                Vec2::splat(100.0 / dpi),
                Vec2::new(70.0 / dpi, 1.0 / dpi),
            )),
            UiTransform {
                rotation: Rot2::radians(f32::from(u16::try_from(index).unwrap()) * 0.4),
                ..default()
            },
        ));
    }
    app.update();
    app.update();
    (app, camera)
}

#[test]
fn camera_outline_extracts_full_one_pixel_gradient_strips_across_dpi() {
    for dpi in [1.0, 1.25, 2.0] {
        let (mut app, camera) = strip_scene(dpi);
        let mut render = World::new();
        let mapped = render.spawn_empty().id();
        // Bevy stores the render-world counterpart on the main-world camera.
        // Entity IDs belong to separate Worlds and need not coincide.
        app.world_mut()
            .entity_mut(camera)
            .insert(RenderEntity::from(mapped));
        let mut main = MainWorld::default();
        core::mem::swap(&mut *main, app.world_mut());
        render.insert_resource(main);
        render.init_resource::<ExtractedUiNodes>();
        render.run_system_once(extract_uinode_images).unwrap();
        let nodes = render.resource::<ExtractedUiNodes>();
        assert_eq!(nodes.uinodes.len(), 4);
        for node in &nodes.uinodes {
            assert_eq!(node.extracted_camera_entity, mapped);
            let ExtractedUiItem::Node { rect, color, .. } = &node.item else {
                panic!("camera edge must extract as an image quad");
            };
            assert_eq!(
                rect.width().to_bits(),
                70.0_f32.to_bits(),
                "extracted edge width={} at DPI={dpi}",
                rect.width()
            );
            assert_eq!(rect.height().to_bits(), 1.0_f32.to_bits());
            assert_eq!(color.alpha.to_bits(), 1.0_f32.to_bits());
            // Extraction retains the rotated long axis rather than fitting the
            // source's 2:1 aspect ratio into two physical pixels at its center.
            let axis = node.transform.transform_vector2(Vec2::X);
            assert!((axis.length() - 1.0).abs() < 0.000_001);
        }
    }
}
