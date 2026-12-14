use super::*;
use crate::render::sorted_view::submission::{MeshRegistration, ModelSubmission};
use bevy::{
    camera::primitives::{Aabb, Sphere},
    math::Affine3A,
};

fn submission() -> ModelSubmission {
    ModelSubmission {
        mesh: Arc::new(MeshRegistration {
            name: "RIGID".into(),
            house_color: false,
            bounds: Aabb::default(),
            scene_bounds: Aabb::default(),
            scene_sphere: Sphere {
                center: Vec3::ZERO.into(),
                radius: 1.0,
            },
            sphere_radius: 1.0,
            sphere_center: Vec3::ZERO,
            vertices: 3,
            indices: 3,
            skin: false,
        }),
        color: [0; 3],
        bound_transform: crate::render::sorted_view::submission::bound_transform([
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0; 3],
        ]),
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
fn unchanged_production_pose_keeps_submission_tick_but_changed_bound_is_published() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>();
    let root = app.world_mut().spawn_empty().id();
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
                    vertices: Vec::new(),
                }),
            },
            Mesh3d::default(),
            ChildOf(root),
            Visibility::Inherited,
            Transform::IDENTITY,
            model_render::RigidMesh {
                local: Affine3A::IDENTITY,
                model_offset: Vec3::ZERO,
            },
            submission(),
        ))
        .id();
    for (translation, changed) in [
        (0.0, false),
        (0.0, false),
        (-0.0, true),
        (-0.0, false),
        (3.0, true),
    ] {
        let before = app
            .world()
            .entity(child)
            .get_ref::<ModelSubmission>()
            .unwrap()
            .last_changed();
        let bound = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [translation, 0.0, 0.0],
        ];
        let poses = BTreeMap::from([(
            (root, 0, 0),
            Frame {
                supply: None,
                height_offset: 0.0,
                meshes: Some(vec![MeshPose {
                    rigid_transform: Some(bound),
                    model_offset: [0.0; 3],
                    bound_transform: bound,
                    positions: Vec::new(),
                    normals: None,
                    visible: true,
                }]),
            },
        )]);
        app.world_mut()
            .run_system_once(
                move |mut meshes: ResMut<Assets<Mesh>>, mut parts: Query<AnimatedMesh>| {
                    apply_poses(&mut meshes, &mut parts, &poses, &[child]);
                },
            )
            .unwrap();
        let entity = app.world().entity(child);
        let submission = entity.get_ref::<ModelSubmission>().unwrap();
        assert_eq!(
            submission.bound_transform.to_cols_array().map(f32::to_bits),
            crate::render::sorted_view::submission::bound_transform(bound)
                .to_cols_array()
                .map(f32::to_bits)
        );
        assert_eq!(submission.last_changed() != before, changed);
    }
}
