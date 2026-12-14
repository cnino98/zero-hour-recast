use super::*;
use crate::render::sorted_view::submission::{MeshRegistration, ModelSubmission};
use bevy::camera::primitives::{Aabb, Sphere};
use std::sync::Arc;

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
        bound_transform: Affine3A::IDENTITY,
        rigid_model_world: None,
        mesh_order: 0,
        subobject_order: 0,
        pass: 0,
        polygon_order: 0,
        shader: [0; 16],
        vertex_material: Vec::new(),
    }
}

fn fixture() -> (App, Entity, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TransformPlugin))
        .add_systems(
            PostUpdate,
            update_rigid_meshes.after(TransformSystems::Propagate),
        );
    let root = app
        .world_mut()
        .spawn(Transform::from_xyz(10.0, 20.0, 30.0).with_scale(Vec3::new(2.0, 3.0, 4.0)))
        .id();
    let other = app
        .world_mut()
        .spawn(Transform::from_xyz(-7.0, 2.0, 9.0))
        .id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(root),
            Transform::from_xyz(0.0, -2.0, 0.0),
            Visibility::Inherited,
            RigidMesh {
                local: Affine3A::from_mat3_translation(
                    Mat3::from_cols(Vec3::new(1.0, 0.5, 0.0), Vec3::Y * 2.0, Vec3::Z),
                    Vec3::new(2.0, 3.0, 4.0),
                ),
                model_offset: Vec3::X,
            },
            submission(),
        ))
        .id();
    app.update();
    (app, root, other, child)
}

fn ticks(app: &App, child: Entity) -> (u32, u32) {
    let entity = app.world().entity(child);
    (
        entity
            .get_ref::<GlobalTransform>()
            .unwrap()
            .last_changed()
            .get(),
        entity
            .get_ref::<ModelSubmission>()
            .unwrap()
            .last_changed()
            .get(),
    )
}

fn assert_current(app: &App, child: Entity) {
    let world = app.world();
    let parent = world.get::<ChildOf>(child).unwrap().parent();
    let root = world.get::<GlobalTransform>(parent).unwrap().affine();
    let height = world.get::<Transform>(child).unwrap().compute_affine();
    let rigid = world.get::<RigidMesh>(child).unwrap();
    let expected = GlobalTransform::from(Mat4::from(root * height * rigid.local));
    assert_eq!(world.get::<GlobalTransform>(child), Some(&expected));
    assert_eq!(
        world
            .get::<ModelSubmission>(child)
            .unwrap()
            .rigid_model_world,
        Some(root * height * Affine3A::from_translation(rigid.model_offset))
    );
}

#[test]
fn stable_inputs_keep_output_ticks_and_tag_normalization_independent() {
    let (mut app, _, _, child) = fixture();
    let before = ticks(&app, child);
    for _ in 0..3 {
        app.update();
        assert_eq!(ticks(&app, child), before);
        assert_current(&app, child);
    }
    app.world_mut()
        .entity_mut(child)
        .insert(MeshTag(CLEAR_DRAWABLE | 128));
    app.update();
    assert_eq!(
        app.world().get::<MeshTag>(child).unwrap().0,
        CLEAR_DRAWABLE | RIGID_NORMAL
    );
    assert_eq!(ticks(&app, child), before);
    assert_current(&app, child);
}

#[test]
fn root_bone_height_offset_reparent_and_external_world_writes_refresh_same_frame() {
    let (mut app, root, other, child) = fixture();
    app.world_mut()
        .get_mut::<Transform>(root)
        .unwrap()
        .translation
        .x += 4.0;
    app.update();
    assert_current(&app, child);
    app.world_mut()
        .get_mut::<RigidMesh>(child)
        .unwrap()
        .local
        .translation
        .y += 3.0;
    app.update();
    assert_current(&app, child);
    app.world_mut()
        .get_mut::<Transform>(child)
        .unwrap()
        .translation
        .y -= 5.0;
    app.update();
    assert_current(&app, child);
    app.world_mut()
        .get_mut::<RigidMesh>(child)
        .unwrap()
        .model_offset
        .z += 2.0;
    app.update();
    assert_current(&app, child);
    app.world_mut().entity_mut(child).insert(ChildOf(other));
    app.update();
    assert_current(&app, child);
    *app.world_mut().get_mut::<GlobalTransform>(child).unwrap() = GlobalTransform::IDENTITY;
    app.update();
    assert_current(&app, child);
}

#[test]
fn replaced_submissions_hidden_reveal_and_new_frozen_instances_refresh_same_frame() {
    let (mut app, root, other, child) = fixture();
    let height = *app.world().get::<Transform>(child).unwrap();
    let rigid = *app.world().get::<RigidMesh>(child).unwrap();
    let frozen = app
        .world_mut()
        .spawn((
            ChildOf(other),
            height,
            rigid,
            submission(),
            Visibility::Hidden,
        ))
        .id();
    app.update();
    assert_current(&app, frozen);
    app.world_mut().entity_mut(child).insert(submission());
    app.update();
    assert_current(&app, child);
    app.world_mut()
        .entity_mut(child)
        .remove::<ModelSubmission>();
    app.update();
    app.world_mut()
        .entity_mut(child)
        .insert((submission(), Visibility::Hidden));
    app.world_mut()
        .get_mut::<Transform>(root)
        .unwrap()
        .translation
        .z += 8.0;
    app.update();
    assert_current(&app, child);
    assert_current(&app, frozen);
    app.world_mut()
        .entity_mut(child)
        .insert(Visibility::Inherited);
    app.update();
    assert_current(&app, child);
    assert_current(&app, frozen);
}
