use super::*;
use bevy::camera::visibility::VisibilityPlugin;

fn app() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>();
    app.init_resource::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>();
    app.add_plugins((MinimalPlugins, TransformPlugin, VisibilityPlugin));
    app.add_systems(
        PostUpdate,
        update
            .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
    app.add_systems(
        PostUpdate,
        skip_invisible.after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
    let pass = app
        .world_mut()
        .spawn((
            Camera3d {
                depth_load_op: Camera3dDepthLoadOp::Load,
                ..default()
            },
            Camera {
                clear_color: ClearColorConfig::None,
                output_mode: CameraOutputMode::Skip,
                ..default()
            },
            ScenePassCamera,
            RenderLayers::layer(3),
        ))
        .id();
    let final_pass = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            ScenePassCamera,
            RenderLayers::layer(10),
        ))
        .id();
    (app, pass, final_pass)
}

#[test]
fn new_mesh_layer_change_and_inherited_visibility_reactivate_in_the_same_update() {
    let (mut app, pass, final_pass) = app();
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
    assert!(app.world().get::<Camera>(final_pass).unwrap().is_active);
    let root = app.world_mut().spawn(Visibility::Inherited).id();
    let mesh = app
        .world_mut()
        .spawn((Mesh3d::default(), RenderLayers::layer(3), ChildOf(root)))
        .id();
    app.update();
    assert!(app.world().get::<Camera>(pass).unwrap().is_active);
    app.world_mut()
        .entity_mut(mesh)
        .insert(RenderLayers::layer(7));
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
    app.world_mut()
        .entity_mut(mesh)
        .insert(RenderLayers::layer(3));
    app.world_mut().entity_mut(root).insert(Visibility::Hidden);
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
    app.world_mut()
        .entity_mut(root)
        .insert(Visibility::Inherited);
    app.update();
    assert!(app.world().get::<Camera>(pass).unwrap().is_active);
    app.world_mut().despawn(mesh);
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
}

#[test]
fn clear_and_world_cameras_remain_active_without_meshes() {
    let (mut app, pass, _) = app();
    app.world_mut().entity_mut(pass).insert(WorldCamera);
    let clear = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            Camera {
                output_mode: CameraOutputMode::Skip,
                ..default()
            },
            ScenePassCamera,
            RenderLayers::layer(8),
        ))
        .id();
    app.update();
    assert!(app.world().get::<Camera>(pass).unwrap().is_active);
    assert!(app.world().get::<Camera>(clear).unwrap().is_active);
}

#[test]
fn current_camera_visibility_skips_offscreen_layers_and_reenters_without_a_frame_delay() {
    use bevy::camera::primitives::{Aabb, Frustum};
    let (mut app, pass, final_pass) = app();
    app.world_mut().entity_mut(pass).insert(Frustum(
        bevy::math::primitives::ViewFrustum::from_clip_from_world(&Mat4::perspective_rh(
            std::f32::consts::FRAC_PI_2,
            1.0,
            0.1,
            100.0,
        )),
    ));
    let mesh = app
        .world_mut()
        .spawn((
            Mesh3d::default(),
            RenderLayers::layer(3),
            Transform::from_xyz(100.0, 0.0, -10.0),
            Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5)),
        ))
        .id();
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
    assert!(app.world().get::<Camera>(final_pass).unwrap().is_active);
    assert!(
        app.world()
            .get::<VisibleEntities>(pass)
            .unwrap()
            .is_empty(std::any::TypeId::of::<Mesh3d>())
    );
    app.world_mut()
        .get_mut::<Transform>(mesh)
        .unwrap()
        .translation
        .x = 0.0;
    app.update();
    assert!(app.world().get::<Camera>(pass).unwrap().is_active);
    assert_eq!(
        app.world()
            .get::<VisibleEntities>(pass)
            .unwrap()
            .get(std::any::TypeId::of::<Mesh3d>()),
        [mesh]
    );
    app.world_mut()
        .get_mut::<Transform>(mesh)
        .unwrap()
        .translation
        .x = 100.0;
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
    // GPU-culling meshes have no CPU camera-list entry. Their layer must stay
    // admitted, while an unrelated GPU layer must not keep this pass alive.
    app.world_mut().entity_mut(mesh).insert(NoCpuCulling);
    app.update();
    assert!(app.world().get::<Camera>(pass).unwrap().is_active);
    assert!(
        app.world()
            .get::<VisibleEntities>(pass)
            .unwrap()
            .is_empty(std::any::TypeId::of::<Mesh3d>())
    );
    app.world_mut()
        .entity_mut(mesh)
        .insert(RenderLayers::layer(7));
    app.update();
    assert!(!app.world().get::<Camera>(pass).unwrap().is_active);
}
