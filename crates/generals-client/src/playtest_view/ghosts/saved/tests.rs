use super::*;
use crate::{
    models::model_render::RenderOrder,
    persistence::{decode_value, encode_value},
    playtest_view::PreparedPart,
};
use bevy::{
    asset::{AssetPlugin, RenderAssetUsages},
    render::render_resource::PrimitiveTopology,
};

#[test]
fn frozen_part_rebinds_fresh_assets_and_keeps_subobject_matrix_vertices_uv_and_visibility() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin))
        .init_asset::<Mesh>()
        .init_asset::<SourceMaterial>()
        .add_systems(
            PostUpdate,
            crate::models::model_render::update_rigid_meshes
                .after(bevy::transform::TransformSystems::Propagate),
        );
    let positions = vec![[1.0, 2.0, 3.0], [2.0, 3.0, 4.0], [-1.0, 0.0, 2.0]];
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions),
    );
    let source = SourceMaterial::new([0.2; 3], [0.7; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false);
    let original = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(source.clone());
    let mut frozen = source;
    frozen.parameters.uv_transform = Vec4::new(0.375, 0.125, 1.0, 1.0);
    let material = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(frozen);
    app.insert_resource(Geometry {
        colors: Vec::new(),
        models: vec![vec![PreparedPart {
            rigid_mesh: None,
            light_bounds: None,
            submission: None,
            order: RenderOrder::ordinary(),
            binding: None,
            pickable: false,
            mesh: mesh.clone(),
            materials: vec![original],
        }]],
        generation: 0,
        spawned: 0,
    });
    let root = app
        .world_mut()
        .spawn(Transform::from_xyz(10.0, 20.0, 30.0))
        .id();
    let basis =
        Affine3A::from_cols_array(&[1.0, 0.0, 0.0, 0.25, 1.0, 0.0, 0.0, 0.5, 1.0, 4.0, 5.0, 6.0]);
    let live = app
        .world_mut()
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::from_xyz(0.0, -1.0, 0.0),
            Visibility::Hidden,
            RenderOrder::ordinary(),
            RenderLayers::layer(2),
            RigidMesh {
                local: basis,
                model_offset: Vec3::ZERO,
            },
            ChildOf(root),
        ))
        .id();
    app.update();
    let part = capture_part(app.world(), live).unwrap();
    let bytes = encode_value(&part).unwrap();
    app.world_mut().despawn(live);
    let part = decode_value(&bytes).unwrap();
    restore_part(part, root, &RenderInstance::new(), app.world_mut()).unwrap();
    app.update();
    let restored = app.world().get::<Children>(root).unwrap()[0];
    assert_ne!(app.world().get::<Mesh3d>(restored).unwrap().0, mesh);
    let point = app
        .world()
        .get::<GlobalTransform>(restored)
        .unwrap()
        .transform_point(Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(point, Vec3::new(15.5, 27.5, 39.0));
    assert_eq!(
        app.world().get::<Visibility>(restored),
        Some(&Visibility::Hidden)
    );
    let handle = &app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(restored)
        .unwrap()
        .0;
    let material = app
        .world()
        .resource::<Assets<SourceMaterial>>()
        .get(handle)
        .unwrap();
    assert_eq!(
        material.parameters.uv_transform,
        Vec4::new(0.375, 0.125, 1.0, 1.0)
    );
    assert!(material.mapper.is_none());
}
