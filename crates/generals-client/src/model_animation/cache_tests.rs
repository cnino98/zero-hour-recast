use super::*;
use bevy::{asset::AssetPlugin, ecs::system::RunSystemOnce};

#[test]
fn posed_root_children_keep_model_guards_and_leave_other_roots_unchanged() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>();
    let root = app.world_mut().spawn_empty().id();
    let other_root = app.world_mut().spawn_empty().id();
    let binding = Arc::new(model_render::PartBinding {
        vertex_material: 0,
        linear_mapper: None,
        pass: 0,
        mesh: 0,
        vertices: vec![0, 1, 2],
    });
    let mut children = Vec::new();
    for (parent, model) in [(root, 0), (root, 1), (other_root, 0)] {
        children.push(
            app.world_mut()
                .spawn((
                    AnimatedPart {
                        module: 0,
                        model,
                        binding: binding.clone(),
                    },
                    Mesh3d::default(),
                    ChildOf(parent),
                    Visibility::Inherited,
                    Transform::from_xyz(1.0, 9.0, 3.0),
                ))
                .id(),
        );
    }
    let unrelated = app
        .world_mut()
        .spawn((ChildOf(root), Transform::IDENTITY))
        .id();
    let poses = BTreeMap::from([(
        (root, 0, 0),
        Frame {
            supply: None,
            meshes: None,
            height_offset: -20.0,
        },
    )]);
    app.world_mut()
        .run_system_once(
            move |mut meshes: ResMut<Assets<Mesh>>,
                  mut parts: Query<AnimatedMesh>,
                  roots: Query<&Children>| {
                let children: Vec<_> = roots.get(root).unwrap().iter().collect();
                apply_poses(&mut meshes, &mut parts, &poses, &children);
            },
        )
        .unwrap();
    assert_eq!(
        app.world()
            .get::<Transform>(children[0])
            .unwrap()
            .translation
            .to_array()
            .map(f32::to_bits),
        [1.0_f32, -2.0, 3.0].map(f32::to_bits)
    );
    for &child in &children[1..] {
        assert_eq!(
            app.world()
                .get::<Transform>(child)
                .unwrap()
                .translation
                .to_array()
                .map(f32::to_bits),
            [1.0_f32, 9.0, 3.0].map(f32::to_bits)
        );
    }
    assert_eq!(
        *app.world().get::<Transform>(unrelated).unwrap(),
        Transform::IDENTITY
    );
}

#[test]
fn visibility_only_pose_updates_without_mesh_modified_event() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>();
    let binding = Arc::new(model_render::PartBinding {
        vertex_material: 0,
        linear_mapper: None,
        pass: 0,
        mesh: 0,
        vertices: vec![0, 1, 2],
    });
    let mut pose = vec![MeshPose {
        rigid_transform: None,
        model_offset: [0.0; 3],
        bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
        positions: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
        normals: None,
        visible: true,
    }];
    let mut mesh = Mesh::new(
        bevy::render::render_resource::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0; 3]; 3]);
    model_render::deform(&mut mesh, &binding, &pose).unwrap();
    let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let parent = app.world_mut().spawn_empty().id();
    let child = app
        .world_mut()
        .spawn((
            AnimatedPart {
                module: 0,
                model: 0,
                binding,
            },
            Mesh3d(handle),
            ChildOf(parent),
            Visibility::Inherited,
            Transform::IDENTITY,
        ))
        .id();
    app.update();
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<Mesh>>>()
        .clear();
    pose[0].visible = false;
    let poses = BTreeMap::from([(
        (parent, 0, 0),
        Frame {
            supply: None,
            meshes: Some(pose),
            height_offset: -20.0,
        },
    )]);
    app.world_mut()
        .run_system_once(
            move |mut meshes: ResMut<Assets<Mesh>>, mut parts: Query<AnimatedMesh>| {
                apply_poses(&mut meshes, &mut parts, &poses, &[child]);
            },
        )
        .unwrap();
    app.update();
    assert!(
        !app.world_mut()
            .resource_mut::<Messages<AssetEvent<Mesh>>>()
            .drain()
            .any(|event| matches!(event, AssetEvent::Modified { .. }))
    );
    assert_eq!(
        *app.world().get::<Visibility>(child).unwrap(),
        Visibility::Hidden
    );
    assert_eq!(
        app.world()
            .get::<Transform>(child)
            .unwrap()
            .translation
            .y
            .to_bits(),
        (-2.0_f32).to_bits()
    );
}

#[test]
fn repeated_pose_does_not_mark_mesh_modified_but_changed_pose_does() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>();
    let mesh = Mesh::new(
        bevy::render::render_resource::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 3])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0; 3]; 3]);
    let handle = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let parent = app.world_mut().spawn_empty().id();
    let child = app
        .world_mut()
        .spawn((
            AnimatedPart {
                module: 0,
                model: 0,
                binding: Arc::new(model_render::PartBinding {
                    vertex_material: 0,
                    linear_mapper: None,
                    pass: 0,
                    mesh: 0,
                    vertices: vec![0, 1, 2],
                }),
            },
            Mesh3d(handle.clone()),
            ChildOf(parent),
            Visibility::Inherited,
            Transform::IDENTITY,
        ))
        .id();
    app.update();
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<Mesh>>>()
        .clear();
    let unchanged = BTreeMap::from([(
        (parent, 0, 0),
        Frame {
            supply: None,
            meshes: None,
            height_offset: -20.0,
        },
    )]);
    app.world_mut()
        .run_system_once(
            move |mut meshes: ResMut<Assets<Mesh>>, mut parts: Query<AnimatedMesh>| {
                apply_poses(&mut meshes, &mut parts, &unchanged, &[child]);
            },
        )
        .unwrap();
    app.update();
    assert!(
        !app.world_mut()
            .resource_mut::<Messages<AssetEvent<Mesh>>>()
            .drain()
            .any(|event| matches!(event, AssetEvent::Modified { .. }))
    );
    let changed = BTreeMap::from([(
        (parent, 0, 0),
        Frame {
            supply: None,
            meshes: Some(vec![MeshPose {
                rigid_transform: None,
                model_offset: [0.0; 3],
                bound_transform: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]],
                positions: vec![[5.0; 3]; 3],
                normals: None,
                visible: true,
            }]),
            height_offset: -10.0,
        },
    )]);
    app.world_mut()
        .run_system_once(
            move |mut meshes: ResMut<Assets<Mesh>>, mut parts: Query<AnimatedMesh>| {
                apply_poses(&mut meshes, &mut parts, &changed, &[child]);
            },
        )
        .unwrap();
    app.update();
    assert!(
        app.world_mut()
            .resource_mut::<Messages<AssetEvent<Mesh>>>()
            .drain()
            .any(|event| matches!(event, AssetEvent::Modified { id } if id == handle.id()))
    );
    let mut parts = app
        .world_mut()
        .query::<(&AnimatedPart, &Visibility, &Transform)>();
    let (_, visibility, transform) = parts.single(app.world()).unwrap();
    assert_eq!(*visibility, Visibility::Inherited);
    assert_eq!(transform.translation.y.to_bits(), (-1.0_f32).to_bits());
}

mod submission_ticks;
