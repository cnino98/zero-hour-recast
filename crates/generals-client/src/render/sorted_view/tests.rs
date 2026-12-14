use super::submission::{MeshRegistration, ModelSubmission};
use crate::{
    models::model_render::{RenderOrder, RigidMesh},
    playtest_view::WorldCamera,
    render::source_material::SourceMaterial,
};
use bevy::{
    asset::AssetPlugin,
    camera::{
        primitives::{Aabb, Frustum},
        visibility::{RenderLayers, VisibilityPlugin, VisibilitySystems, VisibleEntities},
    },
    mesh::skinning::SkinnedMeshInverseBindposes,
};

use super::geometry::{self, Triangle};
use bevy::{math::Affine3A, prelude::*};

#[test]
fn local_rigid_bounds_apply_bone_once_and_reject_separate_hlod_frustum_misses() {
    use super::{
        rigid_in_frustum, source_bounds,
        submission::{MeshRegistration, ModelSubmission},
    };
    use bevy::camera::primitives::{Aabb, Frustum};
    let frustum = Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world(
        &Mat4::perspective_rh(std::f32::consts::FRAC_PI_2, 1.0, 0.1, 100.0),
    ));
    let bounds = Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5));
    let mesh = std::sync::Arc::new(MeshRegistration {
        name: "rigid".into(),
        house_color: false,
        bounds,
        scene_bounds: bounds,
        scene_sphere: bevy::camera::primitives::Sphere {
            center: Vec3::ZERO.into(),
            radius: 0.866_025_4,
        },
        sphere_radius: 0.5,
        sphere_center: Vec3::ZERO,
        vertices: 3,
        indices: 3,
        skin: false,
    });
    let mut submission = ModelSubmission {
        mesh,
        color: [0; 3],
        bound_transform: Affine3A::from_translation(Vec3::X * 20.0),
        rigid_model_world: Some(Affine3A::from_translation(Vec3::NEG_Z * 10.0)),
        mesh_order: 0,
        subobject_order: 0,
        pass: 0,
        polygon_order: 0,
        shader: [0; 16],
        vertex_material: Vec::new(),
    };
    // HLOD root is in view; its animated rigid child is beyond the right plane.
    let outside = Affine3A::from_translation(Vec3::new(20.0, 0.0, -10.0));
    let bound = source_bounds(None, Some(&submission), outside).unwrap();
    assert_eq!(Vec3::from(bound.center), Vec3::new(20.0, 0.0, -10.0));
    assert!(!rigid_in_frustum(Some(bound), &submission, 1.0, &frustum));
    // The child moves into view, but the native HLOD root is now outside.
    submission.rigid_model_world = Some(outside);
    submission.bound_transform = Affine3A::from_translation(Vec3::NEG_X * 20.0);
    let inside = Affine3A::from_translation(Vec3::NEG_Z * 10.0);
    let bound = source_bounds(None, Some(&submission), inside);
    assert!(!rigid_in_frustum(bound, &submission, 1.0, &frustum));
    submission.rigid_model_world = Some(inside);
    assert!(rigid_in_frustum(bound, &submission, 1.0, &frustum));
    let tangent = Frustum(bevy::math::primitives::ViewFrustum {
        half_spaces: [bevy::math::primitives::HalfSpace::new(Vec4::X); 6],
    });
    std::sync::Arc::get_mut(&mut submission.mesh)
        .unwrap()
        .scene_sphere
        .radius = 1.0;
    submission.rigid_model_world = Some(Affine3A::from_translation(Vec3::NEG_X));
    assert!(rigid_in_frustum(Some(bounds), &submission, 1.0, &tangent));
    submission.rigid_model_world = Some(Affine3A::from_translation(Vec3::NEG_X * 1.001));
    assert!(!rigid_in_frustum(Some(bounds), &submission, 1.0, &tangent));
    submission.rigid_model_world = Some(Affine3A::IDENTITY);
    for (distance, expected) in [(-0.000_000_05, true), (-0.000_000_2, false)] {
        let point = Aabb::from_min_max(Vec3::X * distance, Vec3::X * distance);
        assert_eq!(
            rigid_in_frustum(Some(point), &submission, 1.0, &tangent),
            expected
        );
    }
}

struct RigidVisibilityScene {
    app: App,
    root: Entity,
    source: Entity,
    heat: Entity,
    camera: Entity,
    bounds: Aabb,
    frustum: Frustum,
}

fn collect_rigid_visibility_fixture(world: &mut World) {
    // Keep a unique schedule identity: SortedPlugin already registers update
    // behind its Match guard. Run that exact collector with retained system state.
    world.run_system_cached(super::update).unwrap();
}

fn rigid_visibility_app() -> (App, Entity, Frustum) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        TransformPlugin,
        VisibilityPlugin,
    ))
    .init_asset::<Mesh>()
    .init_asset::<SourceMaterial>()
    .init_asset::<SkinnedMeshInverseBindposes>()
    .add_plugins(super::SortedPlugin)
    // This isolated renderer has no simulation Match resource. Run the real
    // collector unconditionally with its production ordering dependencies.
    .add_systems(
        PostUpdate,
        collect_rigid_visibility_fixture
            .after(crate::models::model_render::update_rigid_meshes)
            .after(bevy::transform::TransformSystems::Propagate)
            .after(VisibilitySystems::VisibilityPropagate)
            .after(VisibilitySystems::UpdateFrusta)
            .before(crate::playtest_view::pass_visibility::update)
            .before(VisibilitySystems::CheckVisibility),
    );
    let frustum = Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world(
        &Mat4::perspective_rh(std::f32::consts::FRAC_PI_2, 1.0, 0.1, 100.0),
    ));
    let camera = app
        .world_mut()
        .spawn((
            WorldCamera,
            Camera::default(),
            GlobalTransform::IDENTITY,
            frustum,
            VisibleEntities::default(),
            RenderLayers::layer(2),
        ))
        .id();
    app.world_mut().spawn((
        crate::playtest_view::ScenePassCamera,
        Camera::default(),
        frustum,
        RenderLayers::layer(2),
    ));
    crate::playtest_view::visibility_traversal::register(&mut app);
    (app, camera, frustum)
}

fn rigid_scene_submission(bounds: Aabb) -> ModelSubmission {
    ModelSubmission {
        mesh: std::sync::Arc::new(MeshRegistration {
            name: "rigid".into(),
            house_color: false,
            bounds,
            scene_bounds: bounds,
            scene_sphere: bevy::camera::primitives::Sphere {
                center: Vec3::ZERO.into(),
                radius: 0.866_025_4,
            },
            sphere_radius: 0.5,
            sphere_center: Vec3::ZERO,
            vertices: 3,
            indices: 3,
            skin: false,
        }),
        color: [0; 3],
        bound_transform: Affine3A::from_translation(Vec3::NEG_X * 20.0),
        rigid_model_world: None,
        mesh_order: 0,
        subobject_order: 0,
        pass: 0,
        polygon_order: 0,
        shader: [0; 16],
        vertex_material: Vec::new(),
    }
}

fn rigid_visibility_scene() -> RigidVisibilityScene {
    let (mut app, camera, frustum) = rigid_visibility_app();
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(
        geometry::empty_mesh().with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [0.25, 0.0, 0.0], [0.0, 0.25, 0.0]],
        ),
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
    let bounds = Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5));
    let root = app
        .world_mut()
        .spawn((Transform::from_xyz(20.0, 0.0, -10.0), Visibility::Inherited))
        .id();
    let source = app
        .world_mut()
        .spawn((
            ChildOf(root),
            Transform::IDENTITY,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            RenderLayers::layer(2),
            RenderOrder::ordinary(),
            bounds,
            RigidMesh::new(
                [
                    [1.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [-200.0, 0.0, 0.0],
                ],
                [0.0; 3],
            ),
            rigid_scene_submission(bounds),
        ))
        .id();
    let heat = app
        .world_mut()
        .spawn((
            crate::world::stealth_view::HeatPart { source },
            ChildOf(root),
            Transform::IDENTITY,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            RenderLayers::layer(2),
            bounds,
            RigidMesh {
                local: Affine3A::from_translation(Vec3::NEG_X * 20.0),
                model_offset: Vec3::ZERO,
            },
        ))
        .id();
    RigidVisibilityScene {
        app,
        root,
        source,
        heat,
        camera,
        bounds,
        frustum,
    }
}

#[test]
fn ordinary_rigid_collect_culls_hlod_before_actual_camera_visibility_and_restores_it() {
    let RigidVisibilityScene {
        mut app,
        root,
        source,
        heat,
        camera,
        bounds,
        ..
    } = rigid_visibility_scene();
    app.update();
    assert_eq!(
        app.world()
            .get::<GlobalTransform>(source)
            .unwrap()
            .translation(),
        Vec3::new(0.0, 0.0, -10.0)
    );
    assert!(!app.world().get::<ViewVisibility>(source).unwrap().get());
    assert!(!app.world().get::<ViewVisibility>(heat).unwrap().get());
    assert_eq!(
        app.world().get::<RenderLayers>(heat),
        Some(&RenderLayers::none())
    );
    assert!(
        app.world()
            .get::<VisibleEntities>(camera)
            .unwrap()
            .get(std::any::TypeId::of::<Mesh3d>())
            .is_empty()
    );
    // Both the HLOD and its rigid leaf move into view this same frame.
    app.world_mut()
        .get_mut::<Transform>(root)
        .unwrap()
        .translation
        .x = 0.0;
    app.world_mut()
        .get_mut::<RigidMesh>(source)
        .unwrap()
        .local
        .translation
        .x = 0.0;
    app.world_mut()
        .get_mut::<RigidMesh>(heat)
        .unwrap()
        .local
        .translation
        .x = 0.0;
    app.update();
    assert!(app.world().get::<ViewVisibility>(source).unwrap().get());
    assert!(app.world().get::<ViewVisibility>(heat).unwrap().get());
    let visible = app
        .world()
        .get::<VisibleEntities>(camera)
        .unwrap()
        .get(std::any::TypeId::of::<Mesh3d>());
    assert_eq!(visible.len(), 2);
    assert!(visible.contains(&source) && visible.contains(&heat));
    // The authored bounds must survive Bevy's Changed<Mesh3d> bounds system.
    assert_eq!(
        app.world().get::<Aabb>(source).unwrap().half_extents,
        bounds.half_extents
    );
    app.world_mut()
        .get_mut::<RigidMesh>(source)
        .unwrap()
        .local
        .translation
        .x = 20.0;
    app.update();
    assert!(!app.world().get::<ViewVisibility>(source).unwrap().get());
}

#[test]
fn attached_rigid_hlod_uses_the_rotated_scaled_root_offset() {
    let RigidVisibilityScene {
        mut app,
        root,
        source,
        ..
    } = rigid_visibility_scene();
    // W3DModelDraw::adjustTransformMtx translates the HLOD root in the rotated,
    // scaled drawable basis. Both signs move an otherwise rejected root inside.
    for sign in [-1.0, 1.0] {
        *app.world_mut().get_mut::<Transform>(root).unwrap() =
            Transform::from_xyz(sign * 13.0, 0.0, -10.0)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(2.0, 3.0, 1.0));
        {
            let mut rigid = app.world_mut().get_mut::<RigidMesh>(source).unwrap();
            rigid.local.translation = (Vec3::Y * (sign * 2.0)).into();
            rigid.model_offset = Vec3::Y * (sign * 2.0);
        }
        app.update();
        assert!(app.world().get::<ViewVisibility>(source).unwrap().get());
        let position = app
            .world()
            .get::<GlobalTransform>(source)
            .unwrap()
            .translation();
        // Quarter-turn quaternion rounding is below 2e-6 render units here.
        assert!(
            (position - Vec3::new(sign * 7.0, 0.0, -10.0))
                .abs()
                .max_element()
                < 0.000_002
        );
        app.world_mut()
            .get_mut::<RigidMesh>(source)
            .unwrap()
            .model_offset = Vec3::ZERO;
        app.update();
        assert!(
            !app.world().get::<ViewVisibility>(source).unwrap().get(),
            "leaf still inside, but HLOD attachment was omitted"
        );
    }
}

#[test]
fn ordinary_rigid_visibility_uses_native_sphere_scale_and_world_aabb() {
    let RigidVisibilityScene {
        mut app,
        root,
        source,
        frustum,
        ..
    } = rigid_visibility_scene();
    // The HLOD sphere intersects the right plane while its authored box misses.
    // This must reach actual Bevy visibility, not just a helper predicate.
    *app.world_mut().get_mut::<Transform>(root).unwrap() = Transform::from_xyz(11.1, 0.0, -10.0);
    {
        let mut rigid = app.world_mut().get_mut::<RigidMesh>(source).unwrap();
        rigid.local = Affine3A::from_translation(Vec3::NEG_X * 11.1);
        rigid.model_offset = Vec3::ZERO;
    }
    app.update();
    let submission = app.world().get::<ModelSubmission>(source).unwrap();
    assert!(!frustum.intersects_obb(
        &submission.mesh.scene_bounds,
        &submission.rigid_model_world.unwrap(),
        true,
        true,
    ));
    assert!(app.world().get::<ViewVisibility>(source).unwrap().get());
    // ObjectScale controls radius independently of the root's affine axes.
    // The raw 1.005 value must survive the old sorted 0.01 scale classification.
    app.world_mut()
        .get_mut::<Transform>(root)
        .unwrap()
        .translation
        .x = 11.2278;
    app.world_mut()
        .get_mut::<RigidMesh>(source)
        .unwrap()
        .local
        .translation
        .x = -11.2278;
    app.update();
    assert!(!app.world().get::<ViewVisibility>(source).unwrap().get());
    app.world_mut()
        .entity_mut(root)
        .insert(super::SourceScale(1.005));
    app.update();
    assert!(app.world().get::<ViewVisibility>(source).unwrap().get());
    assert_eq!(super::source_scale(1.005).to_bits(), 1.0_f32.to_bits());
    app.world_mut()
        .entity_mut(root)
        .remove::<super::SourceScale>();
    // Native rigid mesh culling uses the world AABB. The tighter Bevy OBB
    // would reject this rotated leaf, so it must not run a second culling gate.
    *app.world_mut().get_mut::<Transform>(root).unwrap() = Transform::from_xyz(0.0, 0.0, -10.0);
    app.world_mut().get_mut::<RigidMesh>(source).unwrap().local =
        Affine3A::from_rotation_translation(
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
            Vec3::X * 12.0,
        );
    let long_bounds = Aabb::from_min_max(Vec3::new(-2.0, -0.1, -0.1), Vec3::new(2.0, 0.1, 0.1));
    app.world_mut().entity_mut(source).insert(long_bounds);
    std::sync::Arc::get_mut(
        &mut app
            .world_mut()
            .get_mut::<ModelSubmission>(source)
            .unwrap()
            .mesh,
    )
    .unwrap()
    .bounds = long_bounds;
    app.update();
    let world = app.world().get::<GlobalTransform>(source).unwrap().affine();
    assert!(!frustum.intersects_obb(&long_bounds, &world, true, true));
    assert!(app.world().get::<ViewVisibility>(source).unwrap().get());
}

fn triangle(depth: f32, node: usize) -> Triangle {
    Triangle {
        vertices: [0, 1, 2],
        node,
        depth,
    }
}

#[test]
fn overlapping_effects_interleave_triangles_instead_of_sorting_whole_emitters() {
    // The first emitter surrounds the second in depth. Either possible whole
    // emitter order produces an incorrect alpha result for one of its faces.
    let mut triangles = vec![triangle(-9.0, 0), triangle(-1.0, 0), triangle(-5.0, 1)];
    geometry::sort(&mut triangles);
    assert_eq!(
        triangles.iter().map(|item| item.node).collect::<Vec<_>>(),
        [0, 1, 0]
    );
    let rgb = triangles.iter().fold([0.0; 3], |background, triangle| {
        let source = if triangle.node == 0 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        std::array::from_fn(|channel| {
            let foreground = source[channel] * 0.5;
            let background = background[channel] * 0.5;
            foreground + background
        })
    });
    assert_eq!(
        rgb.map(f32::to_bits),
        [0.625_f32, 0.25, 0.0].map(f32::to_bits)
    );
}

#[test]
fn original_sort_retains_small_equal_depth_order_and_large_partition_permutation() {
    let mut small: Vec<_> = (0..16).map(|node| triangle(-1.0, node)).collect();
    geometry::sort(&mut small);
    assert_eq!(
        small.iter().map(|item| item.node).collect::<Vec<_>>(),
        (0..16).collect::<Vec<_>>()
    );
    let mut large: Vec<_> = (0..17).map(|node| triangle(-1.0, node)).collect();
    geometry::sort(&mut large);
    // Direct source median-of-three partition: pivot0 meets right8; the
    // remaining two subranges are stable insertion sorts at equal depths.
    assert_eq!(
        large.iter().map(|item| item.node).collect::<Vec<_>>(),
        [9, 8, 15, 14, 13, 12, 11, 10, 0, 1, 7, 6, 5, 4, 3, 2, 16]
    );
}

#[test]
fn material_runs_keep_source_uv_color_and_world_transform() {
    let mut source = geometry::empty_mesh();
    source.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[0.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0]],
    );
    source.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 3]);
    source.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
    );
    source.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.1, 0.2, 0.3, 0.4]; 3]);
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    geometry::append(
        &source,
        Affine3A::from_translation(Vec3::new(10.0, 20.0, -30.0)),
        Affine3A::IDENTITY,
        4,
        &mut vertices,
        &mut triangles,
    );
    assert_eq!(triangles[0].depth.to_bits(), (-31.0_f32).to_bits());
    assert_eq!(triangles[0].node, 4);
    let mut output = geometry::empty_mesh();
    geometry::fill(&mut output, &vertices, &triangles);
    assert_eq!(
        output.attribute(Mesh::ATTRIBUTE_UV_0),
        source.attribute(Mesh::ATTRIBUTE_UV_0)
    );
    assert_eq!(
        output.attribute(Mesh::ATTRIBUTE_COLOR),
        source.attribute(Mesh::ATTRIBUTE_COLOR)
    );
    assert_eq!(
        vertices[0].position.map(f32::to_bits),
        [10.0_f32, 20.0, -31.0].map(f32::to_bits)
    );
    assert!(output.final_aabb.is_some());
}

fn run_bytes(world: &World, entity: Entity) -> Vec<u8> {
    let handle = &world.get::<Mesh3d>(entity).unwrap().0;
    let mesh = world.resource::<Assets<Mesh>>().get(handle).unwrap();
    assert!(
        mesh.asset_usage
            .contains(bevy::asset::RenderAssetUsages::RENDER_WORLD)
    );
    let stride = mesh.get_vertex_buffer_size() / mesh.count_vertices();
    let region = &world.get::<super::SortedRange>(entity).unwrap().0;
    let start = usize::try_from(region.start).unwrap() * stride;
    let end = usize::try_from(region.end).unwrap() * stride;
    mesh.create_packed_vertex_buffer_data()[start..end].to_vec()
}

fn scene() -> (App, Entity, Entity) {
    use super::{Pool, update};
    use crate::{playtest_view::WorldCamera, render::source_material::SourceMaterial};
    use bevy::camera::visibility::RenderLayers;
    let mut app = App::new();
    app.insert_resource(Assets::<Mesh>::default());
    app.insert_resource(Assets::<SourceMaterial>::default());
    app.insert_resource(Pool {
        vertices: Vec::new(),
        triangles: Vec::new(),
        runs: Vec::new(),
        mesh: None,
        variants: std::collections::HashMap::new(),
        registry: super::submission::Registry::new(),
        sequence: 0,
        instances: std::collections::HashMap::new(),
    });
    super::observe_sources(&mut app);
    app.add_systems(Update, update);
    app.world_mut().spawn((
        WorldCamera,
        GlobalTransform::IDENTITY,
        bevy::camera::primitives::Frustum(
            bevy::math::primitives::ViewFrustum::from_clip_from_world(&Mat4::perspective_rh(
                std::f32::consts::FRAC_PI_2,
                1.0,
                0.1,
                100.0,
            )),
        ),
    ));
    let mut mesh = geometry::empty_mesh();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[0.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 1.0, -1.0]],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 3]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; 3]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; 3]);
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let material = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(SourceMaterial::new(
            [0.0; 3],
            [1.0; 3],
            [0.0; 3],
            0.5,
            AlphaMode::Blend,
            false,
        ));
    let first = app
        .world_mut()
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -10.0)),
            InheritedVisibility::VISIBLE,
            RenderLayers::layer(3),
        ))
        .id();
    // These tests exercise distinct draw state as well as shared geometry.
    let mut second_material = app
        .world()
        .resource::<Assets<SourceMaterial>>()
        .get(&material)
        .unwrap()
        .clone();
    second_material.parameters.opacity = 0.75;
    let second_material = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(second_material);
    let second = app
        .world_mut()
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(second_material),
            GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -20.0)),
            InheritedVisibility::VISIBLE,
            RenderLayers::layer(3),
        ))
        .id();
    (app, first, second)
}

#[test]
fn shared_mesh_instances_keep_independent_poses_and_reuse_batches_on_steady_frames() {
    use super::Pool;
    let (mut app, first, _) = scene();
    app.update();
    let before: Vec<_> = app
        .world()
        .resource::<Pool>()
        .runs
        .iter()
        .map(|run| {
            (
                run.entity,
                app.world().get::<Mesh3d>(run.entity).unwrap().id(),
                run.material.id(),
            )
        })
        .collect();
    assert_eq!(before.len(), 2);
    let depths: Vec<_> = app
        .world()
        .resource::<Pool>()
        .triangles
        .iter()
        .map(|triangle| triangle.depth.to_bits())
        .collect();
    assert_eq!(depths, [-21.0_f32, -11.0].map(f32::to_bits));
    app.update();
    let after: Vec<_> = app
        .world()
        .resource::<Pool>()
        .runs
        .iter()
        .map(|run| {
            (
                run.entity,
                app.world().get::<Mesh3d>(run.entity).unwrap().id(),
                run.material.id(),
            )
        })
        .collect();
    assert_eq!(before, after);
    *app.world_mut().get_mut::<GlobalTransform>(first).unwrap() =
        GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -30.0));
    app.update();
    let depths: Vec<_> = app
        .world()
        .resource::<Pool>()
        .triangles
        .iter()
        .map(|triangle| triangle.depth.to_bits())
        .collect();
    assert_eq!(depths, [-31.0_f32, -21.0].map(f32::to_bits));
}

#[test]
fn hidden_sources_leave_pool_and_map_reload_retires_stale_batch_handles() {
    use super::Pool;
    let (mut app, first, second) = scene();
    app.update();
    *app.world_mut()
        .get_mut::<InheritedVisibility>(first)
        .unwrap() = InheritedVisibility::HIDDEN;
    app.update();
    assert_eq!(app.world().resource::<Pool>().triangles.len(), 1);
    let old: Vec<_> = app
        .world()
        .resource::<Pool>()
        .runs
        .iter()
        .map(|run| {
            (
                run.entity,
                app.world().get::<Mesh3d>(run.entity).unwrap().0.clone(),
                run.material.clone(),
            )
        })
        .collect();
    for (entity, mesh, material) in &old {
        app.world_mut().despawn(*entity);
        app.world_mut().resource_mut::<Assets<Mesh>>().remove(mesh);
        app.world_mut()
            .resource_mut::<Assets<crate::render::source_material::SourceMaterial>>()
            .remove(material);
    }
    app.update();
    assert_eq!(app.world().resource::<Pool>().triangles.len(), 1);
    assert_eq!(app.world().resource::<Pool>().runs.len(), 1);
    assert!(
        !old.iter()
            .any(|(entity, _, _)| *entity == app.world().resource::<Pool>().runs[0].entity)
    );
    assert!(app.world().get_entity(second).is_ok());
}

#[test]
fn offscreen_sources_do_not_enter_or_expand_the_shared_triangle_pool() {
    use super::Pool;
    use crate::render::source_material::SourceMaterial;
    use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
    let (mut app, first, _) = scene();
    let mesh = app.world().get::<Mesh3d>(first).unwrap().0.clone();
    let material = app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(first)
        .unwrap()
        .0
        .clone();
    for _ in 0..1000 {
        app.world_mut().spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            GlobalTransform::from_translation(Vec3::new(1000.0, 0.0, -10.0)),
            InheritedVisibility::VISIBLE,
            RenderLayers::layer(3),
        ));
    }
    app.update();
    assert_eq!(app.world().resource::<Pool>().triangles.len(), 2);
    assert_eq!(app.world().resource::<Pool>().vertices.len(), 6);
    assert_eq!(app.world().resource::<Pool>().runs.len(), 2);
    *app.world_mut().get_mut::<GlobalTransform>(first).unwrap() =
        GlobalTransform::from_translation(Vec3::new(1000.0, 0.0, -10.0));
    app.update();
    assert_eq!(app.world().resource::<Pool>().triangles.len(), 1);
    app.world_mut().entity_mut(first).insert(NoFrustumCulling);
    app.update();
    assert_eq!(app.world().resource::<Pool>().triangles.len(), 2);
}

#[test]
fn model_replacement_joins_scene_head_but_hiding_and_late_parts_keep_membership() {
    use super::{RenderInstance, SubmissionSequence};
    use crate::render::source_material::SourceMaterial;
    let (mut app, first, _) = scene();
    let material = app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(first)
        .unwrap()
        .0
        .clone();
    let instance = RenderInstance::new();
    let old_part = app
        .world_mut()
        .spawn((MeshMaterial3d(material.clone()), instance.clone()))
        .id();
    let old_sequence = app.world().get::<SubmissionSequence>(old_part).unwrap().0;
    let other = app
        .world_mut()
        .spawn((MeshMaterial3d(material.clone()), RenderInstance::new()))
        .id();
    let other_sequence = app.world().get::<SubmissionSequence>(other).unwrap().0;
    app.world_mut()
        .entity_mut(old_part)
        .insert(Visibility::Hidden);
    let late_part = app
        .world_mut()
        .spawn((MeshMaterial3d(material.clone()), instance))
        .id();
    assert_eq!(
        app.world().get::<SubmissionSequence>(late_part).unwrap().0,
        old_sequence
    );
    app.world_mut().despawn(old_part);
    let replacement = app
        .world_mut()
        .spawn((MeshMaterial3d(material), RenderInstance::new()))
        .id();
    assert!(
        app.world()
            .get::<SubmissionSequence>(replacement)
            .unwrap()
            .0
            > other_sequence
    );
    assert!(old_sequence < other_sequence);
}

#[test]
fn cpu_only_particle_sources_keep_exact_sorted_runs_and_direct_transitions() {
    use super::{Pool, SortedSource};
    use crate::effects::particles::ParticleVisual;
    use bevy::{asset::RenderAssetUsages, camera::visibility::RenderLayers};
    let (mut app, first, second) = scene();
    for (system, entity) in [(1, first), (2, second)] {
        app.world_mut().entity_mut(entity).insert(ParticleVisual {
            system,
            draw_order: system,
            batchable: false,
            ground_aligned: false,
            points: 1,
            batch_barrier: 0,
            sections: Vec::new(),
            generation: 0,
            bounded: false,
        });
    }
    let source_handle = app.world().get::<Mesh3d>(first).unwrap().0.clone();
    app.world_mut()
        .resource_mut::<Assets<Mesh>>()
        .get_mut(&source_handle)
        .unwrap()
        .insert_indices(bevy::mesh::Indices::U32(vec![2, 1, 0]));
    app.update();
    let output = |app: &App| {
        app.world()
            .resource::<Pool>()
            .runs
            .iter()
            .map(|run| (run.material.id(), run_bytes(app.world(), run.entity)))
            .collect::<Vec<_>>()
    };
    let original = output(&app);
    assert_eq!(original.len(), 2);
    let handle = app.world().get::<Mesh3d>(first).unwrap().0.clone();
    let before = app
        .world()
        .resource::<Assets<Mesh>>()
        .get(&handle)
        .unwrap()
        .create_packed_vertex_buffer_data();
    app.world_mut()
        .resource_mut::<Assets<Mesh>>()
        .get_mut(&handle)
        .unwrap()
        .asset_usage = RenderAssetUsages::MAIN_WORLD;
    app.update();
    assert_eq!(output(&app), original);
    assert_eq!(
        app.world()
            .resource::<Assets<Mesh>>()
            .get(&handle)
            .unwrap()
            .create_packed_vertex_buffer_data(),
        before
    );
    for entity in [first, second] {
        assert!(app.world().get::<SortedSource>(entity).is_some());
        assert_eq!(
            app.world().get::<RenderLayers>(entity),
            Some(&RenderLayers::none())
        );
    }
    // A ground streak returning to its single point restores direct membership.
    for entity in [first, second] {
        app.world_mut()
            .entity_mut(entity)
            .insert(RenderLayers::layer(7));
    }
    app.world_mut()
        .resource_mut::<Assets<Mesh>>()
        .get_mut(&handle)
        .unwrap()
        .asset_usage |= RenderAssetUsages::RENDER_WORLD;
    app.update();
    for entity in [first, second] {
        assert!(app.world().get::<SortedSource>(entity).is_none());
        assert_eq!(
            app.world().get::<RenderLayers>(entity),
            Some(&RenderLayers::layer(7))
        );
    }
    for run in &app.world().resource::<Pool>().runs {
        assert!(matches!(
            app.world().get::<Visibility>(run.entity),
            Some(Visibility::Hidden)
        ));
    }
    for entity in [first, second] {
        app.world_mut()
            .entity_mut(entity)
            .insert(RenderLayers::layer(3));
    }
    app.world_mut()
        .resource_mut::<Assets<Mesh>>()
        .get_mut(&handle)
        .unwrap()
        .asset_usage = RenderAssetUsages::MAIN_WORLD;
    app.update();
    assert_eq!(output(&app), original);
    assert_eq!(app.world().get::<Mesh3d>(first).unwrap().0, handle);
}

#[test]
fn equivalent_adjacent_materials_share_a_draw_without_changing_sorted_vertex_bytes() {
    use super::Pool;
    use crate::render::source_material::SourceMaterial;
    let (mut app, first, second) = scene();
    let first_material = app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(first)
        .unwrap()
        .0
        .clone();
    let mut same = app
        .world()
        .resource::<Assets<SourceMaterial>>()
        .get(&first_material)
        .unwrap()
        .clone();
    // Both fields are replaced on output; neither may prevent coalescing.
    same.depth_bias = f32::NAN;
    same.force_sorted_phase = true;
    let same = app
        .world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .add(same);
    app.world_mut()
        .entity_mut(second)
        .insert(MeshMaterial3d(same.clone()));
    app.update();
    let world = app.world();
    let pool = world.resource::<Pool>();
    assert_eq!(
        pool.runs.len(),
        1,
        "two distinct material handles with equal draw state need one draw"
    );
    assert_eq!(
        pool.triangles
            .iter()
            .map(|triangle| triangle.depth.to_bits())
            .collect::<Vec<_>>(),
        [-21.0_f32, -11.0].map(f32::to_bits)
    );
    let mut expected = Vec::new();
    for triangle in &pool.triangles {
        // Old node-run output, concatenated in the original global triangle order.
        let mut old = geometry::empty_mesh();
        geometry::fill(&mut old, &pool.vertices, std::slice::from_ref(triangle));
        expected.extend(old.create_packed_vertex_buffer_data());
    }
    assert_eq!(
        world
            .resource::<Assets<Mesh>>()
            .get(pool.mesh.as_ref().unwrap())
            .unwrap()
            .create_packed_vertex_buffer_data(),
        expected
    );
    assert_eq!(
        world
            .resource::<Assets<SourceMaterial>>()
            .get(&pool.runs[0].material)
            .unwrap()
            .depth_bias
            .to_bits(),
        0.0_f32.to_bits()
    );
    // Re-evaluate effective materials every frame: a dynamic change must split.
    app.world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .get_mut(&same)
        .unwrap()
        .parameters
        .point_ambient[2]
        .w = 0.25;
    app.update();
    assert_eq!(app.world().resource::<Pool>().runs.len(), 2);
    let world = app.world();
    let pool = world.resource::<Pool>();
    let materials = world.resource::<Assets<SourceMaterial>>();
    assert_eq!(
        materials
            .get(&pool.runs[0].material)
            .unwrap()
            .parameters
            .point_ambient[2]
            .w
            .to_bits(),
        0.25_f32.to_bits()
    );
    assert_eq!(
        materials
            .get(&pool.runs[1].material)
            .unwrap()
            .parameters
            .point_ambient[2]
            .w
            .to_bits(),
        0.0_f32.to_bits()
    );
}

#[test]
fn sorted_draw_equivalence_retains_uniform_float_bits_and_pipeline_bindings() {
    use super::interchangeable_materials;
    use crate::render::source_material::SourceMaterial;
    let base = SourceMaterial::new([0.0; 3], [1.0; 3], [0.0; 3], 0.5, AlphaMode::Blend, false);
    let mutations: [fn(&mut SourceMaterial); 21] = [
        |m| m.parameters.ambient.x = -0.0,
        |m| m.parameters.diffuse.x = 0.5,
        |m| m.parameters.emissive.x = 0.5,
        |m| m.parameters.scene_ambient.x = 0.5,
        |m| m.parameters.light_color[3].w = 0.5,
        |m| m.parameters.light_direction[2].w = 0.5,
        |m| m.parameters.point_position[1].w = 0.5,
        |m| m.parameters.point_ambient[0].w = 0.5,
        |m| m.parameters.terrain_lights = 1,
        |m| m.parameters.alpha_test = 0.5,
        |m| m.parameters.vertex_diffuse = 3,
        |m| m.parameters.opacity = 0.5,
        |m| m.parameters.primary_gradient = 0,
        |m| m.parameters.shroud_extent.z = -0.0,
        |m| m.alpha_mode = AlphaMode::Add,
        |m| m.double_sided = true,
        |m| m.depth_write = true,
        |m| m.depth_compare = Some(bevy::render::render_resource::CompareFunction::Always),
        |m| m.texture = Some(Handle::default()),
        |m| m.shroud = Some(Handle::default()),
        |m| m.alpha_mode = AlphaMode::Mask(0.25),
    ];
    assert!(interchangeable_materials(&base, &base));
    for (index, change) in mutations.into_iter().enumerate() {
        let mut changed = base.clone();
        change(&mut changed);
        assert!(
            !interchangeable_materials(&base, &changed),
            "draw state {index} cannot merge"
        );
    }
    let mut nan = base.clone();
    nan.parameters.alpha_test = f32::from_bits(0x7fc0_0001);
    assert!(interchangeable_materials(&nan, &nan));
    let mut changed = nan.clone();
    changed.parameters.alpha_test = f32::from_bits(0x7fc0_0002);
    assert!(!interchangeable_materials(&nan, &changed));
    let mut mask = base;
    mask.alpha_mode = AlphaMode::Mask(0.0);
    let mut changed = mask.clone();
    changed.alpha_mode = AlphaMode::Mask(-0.0);
    assert!(!interchangeable_materials(&mask, &changed));
}

#[test]
fn equal_materials_never_merge_across_a_distinct_intervening_sorted_draw() {
    use super::Pool;
    use crate::render::source_material::SourceMaterial;
    let (mut app, first, _) = scene();
    let mesh = app.world().get::<Mesh3d>(first).unwrap().0.clone();
    let material = app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(first)
        .unwrap()
        .0
        .clone();
    app.world_mut().spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        GlobalTransform::from_translation(Vec3::new(0.25, 0.0, -30.0)),
        InheritedVisibility::VISIBLE,
        bevy::camera::visibility::RenderLayers::layer(3),
    ));
    app.update();
    let world = app.world();
    let pool = world.resource::<Pool>();
    assert_eq!(pool.runs.len(), 3, "A/B/A must retain all three draws");
    assert_eq!(
        pool.triangles
            .iter()
            .map(|triangle| triangle.depth.to_bits())
            .collect::<Vec<_>>(),
        [-31.0_f32, -21.0, -11.0].map(f32::to_bits)
    );
    let mut expected = Vec::new();
    for triangle in &pool.triangles {
        let mut old = geometry::empty_mesh();
        geometry::fill(&mut old, &pool.vertices, std::slice::from_ref(triangle));
        expected.extend(old.create_packed_vertex_buffer_data());
    }
    let actual: Vec<_> = pool
        .runs
        .iter()
        .flat_map(|run| run_bytes(world, run.entity))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn extracted_coplanar_slave_pairs_follow_native_insertion_order_instead_of_ids() {
    use crate::effects::particles::ParticleVisual;
    let (mut app, first, second) = scene();
    let mesh = app.world().get::<Mesh3d>(first).unwrap().clone();
    let initial = app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(first)
        .unwrap()
        .0
        .clone();
    app.world_mut()
        .resource_mut::<Assets<SourceMaterial>>()
        .get_mut(&initial)
        .unwrap()
        .parameters
        .opacity = 0.5;
    let mut entities = vec![first, second];
    for opacity in [0.25, 0.9] {
        let mut material = app
            .world()
            .resource::<Assets<SourceMaterial>>()
            .get(&initial)
            .unwrap()
            .clone();
        material.parameters.opacity = opacity;
        let material = app
            .world_mut()
            .resource_mut::<Assets<SourceMaterial>>()
            .add(material);
        entities.push(
            app.world_mut()
                .spawn((
                    mesh.clone(),
                    MeshMaterial3d(material),
                    GlobalTransform::IDENTITY,
                    InheritedVisibility::VISIBLE,
                    RenderLayers::layer(3),
                ))
                .id(),
        );
    }
    // Constructors reserve parent IDs before recursively appending their slaves.
    for (entity, (system, draw_order)) in entities.iter().zip([(0, 1), (1, 0), (2, 3), (3, 2)]) {
        app.world_mut().entity_mut(*entity).insert((
            GlobalTransform::from_translation(Vec3::NEG_Z * 10.0),
            ParticleVisual {
                system,
                draw_order,
                generation: 0,
                bounded: false,
                batchable: false,
                ground_aligned: false,
                points: 1,
                batch_barrier: 0,
                sections: Vec::new(),
            },
        ));
    }
    let expected = [0.75_f32, 0.5, 0.9, 0.25].map(f32::to_bits);
    app.update();
    let pool = app.world().resource::<super::Pool>();
    assert_eq!(pool.triangles.len(), 4);
    assert_eq!(
        pool.runs
            .iter()
            .map(|run| app
                .world()
                .resource::<Assets<SourceMaterial>>()
                .get(&run.material)
                .unwrap()
                .parameters
                .opacity
                .to_bits())
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn extracted_compatible_point_systems_share_native_pool_admission_across_4096_sources() {
    use crate::effects::particles::ParticleVisual;
    let (mut app, first, second) = scene();
    let mut quad = geometry::empty_mesh();
    quad.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [0.0, 0.0, -1.0],
            [1.0, 0.0, -1.0],
            [1.0, 1.0, -1.0],
            [0.0, 1.0, -1.0],
        ],
    );
    quad.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
    quad.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; 4]);
    quad.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; 4]);
    quad.insert_indices(bevy::mesh::Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(quad);
    let material = app
        .world()
        .get::<MeshMaterial3d<SourceMaterial>>(first)
        .unwrap()
        .0
        .clone();
    let mut entities = vec![first, second];
    for _ in 2..4097 {
        entities.push(
            app.world_mut()
                .spawn((
                    GlobalTransform::IDENTITY,
                    InheritedVisibility::VISIBLE,
                    RenderLayers::layer(3),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                ))
                .id(),
        );
    }
    for (index, entity) in entities.into_iter().enumerate() {
        let order = u64::try_from(index).unwrap();
        app.world_mut().entity_mut(entity).insert((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            GlobalTransform::IDENTITY,
            bevy::camera::visibility::NoFrustumCulling,
            ParticleVisual {
                system: order,
                draw_order: order,
                generation: 0,
                bounded: false,
                batchable: true,
                ground_aligned: false,
                points: 1,
                batch_barrier: 0,
                sections: Vec::new(),
            },
        ));
    }
    app.update();
    let pool = app.world().resource::<super::Pool>();
    // 4097 compatible one-point systems consume nine 512-point flushes,
    // rather than overflowing the native 4096-node sorting pool.
    assert_eq!(pool.triangles.len(), 8194);
    assert_eq!(pool.vertices.len(), 16388);
}
