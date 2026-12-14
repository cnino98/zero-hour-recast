use super::*;
use bevy::{
    app::SubApp,
    asset::{AssetApp, AssetPlugin},
    camera::visibility::SetViewVisibility,
    render::{MainWorld, Render, RenderStartup, erased_render_asset::ErasedRenderAssetPlugin},
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_asset::<SourceMaterial>();
    let mut render = SubApp::new();
    render.world_mut().init_resource::<MainWorld>();
    for schedule in [
        Schedule::new(ExtractSchedule),
        Schedule::new(Render),
        Schedule::new(RenderStartup),
    ] {
        render.world_mut().add_schedule(schedule);
    }
    app.insert_sub_app(RenderApp, render);
    app.add_plugins(ErasedRenderAssetPlugin::<MeshMaterial3d<SourceMaterial>>::default());
    register(&mut app);
    app.finish();
    app.cleanup();
    app
}

fn material(app: &mut App) -> Handle<SourceMaterial> {
    app.world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(SourceMaterial::new(
            [1.0; 3],
            [1.0; 3],
            [0.0; 3],
            1.0,
            AlphaMode::Opaque,
            false,
        ))
}

fn extract(app: &mut App) {
    // Run the actual asset-event producer and Bevy erased-asset extraction,
    // followed by the same registered filter used before GPU preparation.
    app.update();
    let mut render = app.remove_sub_app(RenderApp).unwrap();
    {
        let mut main = render.world_mut().resource_mut::<MainWorld>();
        std::mem::swap(app.world_mut(), &mut main);
    }
    render.world_mut().run_schedule(ExtractSchedule);
    {
        let mut main = render.world_mut().resource_mut::<MainWorld>();
        std::mem::swap(app.world_mut(), &mut main);
    }
    app.insert_sub_app(RenderApp, render);
}

#[test]
fn real_extraction_flushes_latest_hidden_material_on_first_visible_reference() {
    let mut app = app();
    let handle = material(&mut app);
    app.world_mut().spawn((
        Mesh3d::default(),
        MeshMaterial3d(handle.clone()),
        ViewVisibility::default(),
    ));
    let sorted = app
        .world_mut()
        .spawn((
            crate::render::sorted_view::SortedBatch,
            Mesh3d::default(),
            MeshMaterial3d(handle.clone()),
            ViewVisibility::default(),
        ))
        .id();
    extract(&mut app);
    let render = app.sub_app(RenderApp).world();
    assert!(
        render
            .resource::<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>()
            .extracted
            .is_empty()
    );
    assert_eq!(render.resource::<Deferred>().0.len(), 1);
    for offset in [0.25, 0.75] {
        {
            let mut materials = app.world_mut().resource_mut::<Assets<SourceMaterial>>();
            let mut material = materials.get_mut(&handle).unwrap();
            material.parameters.uv_transform.z = offset;
            material.parameters.scene_ambient = Vec4::splat(offset);
            material.depth_write = false;
        }
        extract(&mut app);
        let extracted = app
            .sub_app(RenderApp)
            .world()
            .resource::<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>();
        assert!(extracted.extracted.is_empty());
        // Keep cancellation markers for an older Bevy RetryNextUpdate entry.
        assert!(extracted.added.contains(&handle.id()));
        assert!(extracted.modified.contains(&handle.id()));
    }
    let mut expected = app
        .world()
        .resource::<Assets<SourceMaterial>>()
        .get(&handle)
        .unwrap()
        .clone();
    assert!(expected.render_asset_id.is_none());
    expected.render_asset_id = Some(handle.id());
    app.world_mut()
        .get_mut::<ViewVisibility>(sorted)
        .unwrap()
        .set_visible();
    extract(&mut app);
    let render = app.sub_app(RenderApp).world();
    let extracted = render.resource::<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>();
    assert_eq!(extracted.extracted.len(), 1);
    assert_eq!(extracted.extracted[0].0, handle.id());
    assert!(extracted.extracted[0].1 == expected);
    assert!(extracted.added.contains(&handle.id()));
    assert!(extracted.modified.contains(&handle.id()));
    assert!(render.resource::<Deferred>().0.is_empty());
    extract(&mut app);
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>()
            .extracted
            .is_empty()
    );
}

#[test]
fn visible_changes_pass_through_and_unused_hidden_assets_release_pending_state() {
    let mut app = app();
    let visible = material(&mut app);
    let entity = app
        .world_mut()
        .spawn((
            Mesh3d::default(),
            MeshMaterial3d(visible.clone()),
            ViewVisibility::default(),
        ))
        .id();
    app.world_mut()
        .get_mut::<ViewVisibility>(entity)
        .unwrap()
        .set_visible();
    let hidden = material(&mut app);
    let hidden_id = hidden.id();
    extract(&mut app);
    let render = app.sub_app(RenderApp).world();
    let extracted = render.resource::<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>();
    assert_eq!(extracted.extracted.len(), 1);
    assert_eq!(extracted.extracted[0].0, visible.id());
    assert!(render.resource::<Deferred>().0.contains_key(&hidden_id));
    app.world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .get_mut(&visible)
        .unwrap()
        .parameters
        .opacity = 0.5;
    drop(hidden);
    extract(&mut app);
    let extracted = app
        .sub_app(RenderApp)
        .world()
        .resource::<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>();
    assert_eq!(extracted.extracted.len(), 1);
    assert_eq!(
        extracted.extracted[0].1.parameters.opacity.to_bits(),
        0.5_f32.to_bits()
    );
    // Asset handle tracking and its Unused event complete across app updates.
    for _ in 0..3 {
        extract(&mut app);
    }
    assert!(
        !app.world()
            .resource::<Assets<SourceMaterial>>()
            .contains(hidden_id)
    );
    assert!(
        !app.sub_app(RenderApp)
            .world()
            .resource::<Deferred>()
            .0
            .contains_key(&hidden_id)
    );
}
