use super::*;

fn rigid_snapshot_scene() -> (App, Entity, Entity, Handle<Mesh>) {
    use crate::{models::model_render::RigidMesh, render::source_material::mappers::Mappers};
    use bevy::{
        asset::{AssetPlugin, RenderAssetUsages},
        render::render_resource::PrimitiveTopology,
    };
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin))
        .init_asset::<Mesh>()
        .init_asset::<SourceMaterial>()
        .insert_resource(Geometry {
            colors: Vec::new(),
            models: Vec::new(),
            generation: 0,
            spawned: 0,
        })
        .insert_resource(Mappers::new(&mut [], 0))
        .add_systems(
            PostUpdate,
            crate::models::model_render::update_rigid_meshes
                .after(bevy::transform::TransformSystems::Propagate),
        );
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[1.0, 0.0, 0.0]; 3]),
    );
    let material = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(SourceMaterial::new(
            [0.0; 3],
            [1.0; 3],
            [0.0; 3],
            1.0,
            AlphaMode::Opaque,
            false,
        ));
    let live_root = app
        .world_mut()
        .spawn(Transform::from_xyz(10.0, 0.0, 0.0))
        .id();
    let ghost = app
        .world_mut()
        .spawn(Transform::from_xyz(10.0, 0.0, 0.0))
        .id();
    let bounds = bevy::camera::primitives::Aabb::from_min_max(Vec3::ZERO, Vec3::ONE);
    let live = app
        .world_mut()
        .spawn((
            ChildOf(live_root),
            Transform::from_xyz(0.0, -1.0, 0.0),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Visibility::Inherited,
            RenderOrder::ordinary(),
            RenderLayers::layer(2),
            RigidMesh::new(
                [
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [20.0, 0.0, 0.0],
                ],
                [20.0, 0.0, 0.0],
            ),
            attached_submission(bounds),
        ))
        .id();
    (app, ghost, live, mesh)
}

fn attached_submission(bounds: bevy::camera::primitives::Aabb) -> ModelSubmission {
    ModelSubmission {
        mesh: std::sync::Arc::new(crate::render::sorted_view::submission::MeshRegistration {
            name: "attached".into(),
            house_color: false,
            bounds,
            scene_bounds: bounds,
            scene_sphere: bevy::camera::primitives::Sphere {
                center: Vec3::ZERO.into(),
                radius: 0.866_025_4,
            },
            sphere_radius: 1.0,
            sphere_center: Vec3::ZERO,
            vertices: 3,
            indices: 3,
            skin: false,
        }),
        color: [0; 3],
        bound_transform: bevy::math::Affine3A::IDENTITY,
        rigid_model_world: None,
        mesh_order: 0,
        subobject_order: 0,
        pass: 0,
        polygon_order: 0,
        shader: [0; 16],
        vertex_material: Vec::new(),
    }
}

#[test]
fn rigid_snapshot_shares_vertices_and_freezes_the_captured_bone_world_geometry() {
    use crate::models::model_render::RigidMesh;
    use bevy::ecs::system::RunSystemOnce;
    let (mut app, ghost, live, mesh) = rigid_snapshot_scene();
    app.update();
    app.world_mut()
        .run_system_once(
            move |mut commands: Commands, mut resources: SnapshotResources, parts: Query<Part>| {
                snapshot_parts(
                    &mut commands,
                    &mut resources,
                    ghost,
                    vec![parts.get(live).unwrap()],
                );
            },
        )
        .unwrap();
    app.update();
    let frozen = app.world().get::<Children>(ghost).unwrap()[0];
    assert_eq!(app.world().get::<Mesh3d>(frozen).unwrap().0, mesh);
    assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
    app.world_mut()
        .get_mut::<RigidMesh>(live)
        .unwrap()
        .local
        .translation
        .x = 6.0;
    app.world_mut()
        .get_mut::<RigidMesh>(live)
        .unwrap()
        .model_offset = Vec3::X * 6.0;
    app.update();
    let point = |entity| {
        app.world()
            .get::<GlobalTransform>(entity)
            .unwrap()
            .transform_point(Vec3::X)
    };
    assert_eq!(point(live), Vec3::new(17.0, -1.0, 0.0));
    assert_eq!(point(frozen), Vec3::new(13.0, -1.0, 0.0));
    let root_origin = |entity| {
        app.world()
            .get::<ModelSubmission>(entity)
            .unwrap()
            .rigid_model_world
            .unwrap()
            .transform_point3(Vec3::ZERO)
    };
    assert_eq!(root_origin(live), Vec3::new(16.0, -1.0, 0.0));
    assert_eq!(root_origin(frozen), Vec3::new(12.0, -1.0, 0.0));
}
#[cfg(local_validation)]
use crate::{
    models::model_render, playtest_view::PreparedPart, render::source_material::mappers::Mappers,
};
#[cfg(local_validation)]
use bevy::{asset::AssetPlugin, ecs::system::RunSystemOnce};
#[cfg(local_validation)]
use generals_sim::skirmish::{Faction, Kind, visibility::VisibilityRules};

#[test]
fn retained_native_world_memory_resizes_observers_on_generation_change() {
    let mut memory = Memory {
        players: vec![Some(Entity::PLACEHOLDER), None],
        seen: vec![true; 2],
        generation: 1,
    };
    memory.reset_generation(2, 8);
    assert_eq!(memory.players.len(), 8);
    assert!(memory.players.iter().all(Option::is_none));
    assert_eq!(memory.seen, vec![false; 8]);
    assert!(matches!(
        world_status(Status::Fogged, false, &mut memory.seen[7]),
        Status::Shrouded
    ));
    assert!(matches!(
        world_status(Status::Partial, false, &mut memory.seen[7]),
        Status::Partial
    ));
    assert!(matches!(
        world_status(Status::Fogged, false, &mut memory.seen[7]),
        Status::Fogged
    ));
    assert!(matches!(
        world_status(Status::Shrouded, false, &mut memory.seen[7]),
        Status::Shrouded
    ));
    assert!(!memory.seen[7]);
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/playtest_view/ghosts/world_tests/installed_items.rs"
));
