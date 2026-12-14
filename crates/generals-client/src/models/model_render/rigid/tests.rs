use super::*;
use bevy::{
    app::SubApp,
    asset::{AssetEventSystems, AssetPlugin, RenderAssetUsages},
    mesh::VertexAttributeValues,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup,
        mesh::RenderMesh,
        render_asset::{ExtractedAssets, RenderAssetPlugin},
        render_resource::PrimitiveTopology,
    },
    transform::TransformSystems,
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin::default(),
        TransformPlugin,
    ))
    .init_asset::<Mesh>()
    .add_systems(
        PostUpdate,
        update_rigid_meshes
            .after(TransformSystems::Propagate)
            .before(AssetEventSystems),
    );
    let mut render = SubApp::new();
    render.init_resource::<MainWorld>();
    for schedule in [
        Schedule::new(ExtractSchedule),
        Schedule::new(Render),
        Schedule::new(RenderStartup),
    ] {
        render.world_mut().add_schedule(schedule);
    }
    app.insert_sub_app(RenderApp, render);
    app.add_plugins(RenderAssetPlugin::<RenderMesh>::default());
    app.finish();
    app.cleanup();
    app
}

fn extract(app: &mut App) -> Vec<(AssetId<Mesh>, Mesh)> {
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
    let extracted = std::mem::take(
        &mut render
            .world_mut()
            .resource_mut::<ExtractedAssets<RenderMesh>>()
            .extracted,
    );
    app.insert_sub_app(RenderApp, render);
    extracted
}

fn mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[1.0, 2.0, 3.0], [2.0, 2.0, 3.0], [1.0, 3.0, 3.0]],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.6, 0.0, 0.8]; 3])
}

fn positions(app: &App, entity: Entity) -> Vec<[f32; 3]> {
    let mesh = app.world().get::<Mesh3d>(entity).unwrap();
    let mesh = app.world().resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
    let Some(VertexAttributeValues::Float32x3(vertices)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("local positions");
    };
    let world = app.world().get::<GlobalTransform>(entity).unwrap().affine();
    vertices
        .iter()
        .map(|point| world.transform_point3(Vec3::from_array(*point)).to_array())
        .collect()
}

#[test]
fn rigid_instances_extract_one_buffer_and_preserve_shear_height_and_frozen_geometry() {
    let mut app = app();
    let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh());
    let original = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(&handle)
        .unwrap()
        .create_packed_vertex_buffer_data();
    let root = app
        .world_mut()
        .spawn((
            Transform::from_xyz(10.0, 20.0, 30.0).with_scale(Vec3::new(2.0, 3.0, 4.0)),
            crate::render::sorted_view::SourceScale(1.0),
        ))
        .id();
    let other = app
        .world_mut()
        .spawn(Transform::from_xyz(-10.0, 0.0, 0.0))
        .id();
    let rigid = RigidMesh {
        local: Affine3A::from_mat3_translation(
            Mat3::from_cols(Vec3::new(1.0, 0.5, 0.0), Vec3::Y * 2.0, Vec3::Z),
            Vec3::new(2.0, 3.0, 4.0),
        ),
        model_offset: Vec3::ZERO,
    };
    let children: Vec<_> = [root, other]
        .map(|parent| {
            app.world_mut()
                .spawn((
                    Mesh3d(handle.clone()),
                    ChildOf(parent),
                    Transform::from_xyz(0.0, -2.0, 0.0),
                    rigid,
                ))
                .id()
        })
        .into();
    let uploaded = extract(&mut app);
    assert_eq!(uploaded.len(), 1);
    assert_eq!(uploaded[0].0, handle.id());
    assert_eq!(uploaded[0].1.create_packed_vertex_buffer_data(), original);
    assert_eq!(
        positions(&app, children[0]),
        [[16.0, 36.5, 58.0], [18.0, 38.0, 58.0], [16.0, 42.5, 58.0]]
    );
    assert_eq!(
        positions(&app, children[1])[0].map(f32::to_bits),
        [-7.0, 5.5, 7.0].map(f32::to_bits)
    );
    let frozen_root = app
        .world_mut()
        .spawn(Transform::from_xyz(100.0, 0.0, 0.0))
        .id();
    let frozen = app
        .world_mut()
        .spawn((
            Mesh3d(handle.clone()),
            ChildOf(frozen_root),
            Transform::from_xyz(0.0, -2.0, 0.0),
            rigid,
        ))
        .id();
    app.world_mut()
        .get_mut::<RigidMesh>(children[0])
        .unwrap()
        .local
        .translation
        .x += 1.0;
    assert!(extract(&mut app).is_empty());
    assert_eq!(
        positions(&app, children[0])[0].map(f32::to_bits),
        [18.0, 36.5, 58.0].map(f32::to_bits)
    );
    assert_eq!(
        positions(&app, frozen)[0].map(f32::to_bits),
        [103.0, 5.5, 7.0].map(f32::to_bits)
    );
    for _ in 0..3 {
        assert!(extract(&mut app).is_empty());
        assert_eq!(
            positions(&app, children[0])[0].map(f32::to_bits),
            [18.0, 36.5, 58.0].map(f32::to_bits)
        );
        assert_eq!(
            positions(&app, frozen)[0].map(f32::to_bits),
            [103.0, 5.5, 7.0].map(f32::to_bits)
        );
    }
    assert_eq!(
        app.world()
            .resource::<Assets<Mesh>>()
            .get(&handle)
            .unwrap()
            .create_packed_vertex_buffer_data(),
        original
    );
}

#[test]
fn native_hlod_child_normal_tag_preserves_clear_bit_without_inheriting_root_scale() {
    let mut app = app();
    let root = app
        .world_mut()
        .spawn((
            Transform::IDENTITY,
            crate::render::sorted_view::SourceScale(2.0),
        ))
        .id();
    let leaf = app
        .world_mut()
        .spawn((
            ChildOf(root),
            Transform::IDENTITY,
            RigidMesh {
                local: Affine3A::IDENTITY,
                model_offset: Vec3::ZERO,
            },
            MeshTag(CLEAR_DRAWABLE),
        ))
        .id();
    app.update();
    assert_eq!(
        app.world().get::<MeshTag>(leaf).unwrap().0,
        CLEAR_DRAWABLE | RIGID_NORMAL
    );
    app.world_mut()
        .entity_mut(root)
        .remove::<crate::render::sorted_view::SourceScale>();
    app.update();
    assert_eq!(
        app.world().get::<MeshTag>(leaf).unwrap().0,
        CLEAR_DRAWABLE | RIGID_NORMAL
    );
    app.world_mut()
        .entity_mut(root)
        .insert(crate::render::sorted_view::SourceScale(1.0));
    app.update();
    assert_eq!(
        app.world().get::<MeshTag>(leaf).unwrap().0,
        CLEAR_DRAWABLE | RIGID_NORMAL
    );
}

mod change_inputs;
