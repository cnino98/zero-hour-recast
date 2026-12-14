use super::*;
use bevy::camera::{
    Viewport,
    primitives::{Aabb, Sphere},
    visibility::{
        NoAutoAabb, NoFrustumCulling, VisibilityClass, VisibilityPlugin, VisibilityRangePlugin,
    },
};
use std::{any::TypeId, collections::BTreeMap};

#[derive(Component)]
struct Item(usize);
struct ExtraClass;

struct Scene {
    app: App,
    cameras: Vec<Entity>,
    items: Vec<Entity>,
    parent: Entity,
}

fn frustum(translation: Vec3) -> Frustum {
    Frustum(bevy::math::primitives::ViewFrustum::from_clip_from_world(
        &(Mat4::perspective_rh(std::f32::consts::FRAC_PI_2, 1.0, 0.1, 100.0)
            * Mat4::from_translation(-translation)),
    ))
}

fn scene(shared: bool) -> Scene {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
        .init_resource::<TraversalCounts>()
        .add_plugins((
            MinimalPlugins,
            TransformPlugin,
            VisibilityPlugin,
            VisibilityRangePlugin,
        ));
    let mut cameras = Vec::new();
    for index in 0..5 {
        let mut entity = app.world_mut().spawn((
            Camera::default(),
            VisibleEntities::default(),
            GlobalTransform::IDENTITY,
            frustum(Vec3::ZERO),
        ));
        if index == 0 {
            entity.insert((WorldCamera, RenderLayers::layer(0)));
        } else if index < 4 {
            entity.insert(ScenePassCamera);
            if index != 3 {
                entity.insert(RenderLayers::from_layers(&[index, 7]));
            }
        } else {
            // An unrelated view retains its independent stock traversal.
            entity.insert(RenderLayers::layer(2));
        }
        cameras.push(entity.id());
    }
    let parent = app
        .world_mut()
        .spawn((Visibility::Inherited, Transform::IDENTITY))
        .id();
    let mut items = Vec::new();
    for index in 0..8 {
        let mut entity = app.world_mut().spawn((
            Item(index),
            Mesh3d::default(),
            NoAutoAabb,
            Transform::from_xyz(0.0, 0.0, -10.0),
        ));
        if index != 0 {
            entity.insert(RenderLayers::from_layers(&[index % 3, 7]));
        }
        if index % 2 == 0 {
            entity.insert(Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5)));
        }
        items.push(entity.id());
    }
    app.world_mut().entity_mut(items[1]).insert(ChildOf(parent));
    app.world_mut()
        .entity_mut(items[2])
        .insert(NoFrustumCulling);
    app.world_mut().entity_mut(items[3]).insert(NoCpuCulling);
    app.world_mut().entity_mut(items[5]).insert(Sphere {
        center: Vec3::new(0.0, 0.0, -10.0).into(),
        radius: 0.5,
    });
    app.world_mut()
        .get_mut::<VisibilityClass>(items[6])
        .unwrap()
        .push(TypeId::of::<ExtraClass>());
    // ViewVisibility must still update for entities without a render class.
    app.world_mut()
        .entity_mut(items[7])
        .remove::<VisibilityClass>();
    if shared {
        register(&mut app);
    }
    Scene {
        app,
        cameras,
        items,
        parent,
    }
}

fn camera_lists(scene: &Scene) -> Vec<BTreeMap<TypeId, Vec<usize>>> {
    scene
        .cameras
        .iter()
        .map(|camera| {
            let visible = scene.app.world().get::<VisibleEntities>(*camera).unwrap();
            assert!(visible.entities.contains_key(&TypeId::of::<Mesh3d>()));
            visible
                .entities
                .iter()
                .map(|(class, entities)| {
                    assert!(entities.windows(2).all(|pair| pair[0] <= pair[1]));
                    let mut items: Vec<_> = entities
                        .iter()
                        .map(|entity| scene.app.world().get::<Item>(*entity).unwrap().0)
                        .collect();
                    items.sort_unstable();
                    (*class, items)
                })
                .filter(|(_, items)| !items.is_empty())
                .collect()
        })
        .collect()
}

fn equivalent(stock: &mut Scene, shared: &mut Scene) {
    stock.app.update();
    shared.app.update();
    assert_eq!(camera_lists(stock), camera_lists(shared));
    for (&original, &optimized) in stock.items.iter().zip(&shared.items) {
        let left = stock
            .app
            .world()
            .get::<ViewVisibility>(original)
            .map(|visibility| visibility.get());
        let right = shared
            .app
            .world()
            .get::<ViewVisibility>(optimized)
            .map(|visibility| visibility.get());
        assert_eq!(left, right);
    }
    for (&original, &optimized) in stock.cameras.iter().zip(&shared.cameras) {
        assert_eq!(
            stock.app.world().get::<Camera>(original).unwrap().is_active,
            shared
                .app
                .world()
                .get::<Camera>(optimized)
                .unwrap()
                .is_active
        );
        assert_eq!(
            stock.app.world().get::<RenderLayers>(original),
            shared.app.world().get::<RenderLayers>(optimized)
        );
    }
}

fn counts(scene: &Scene) -> (usize, usize) {
    let counts = scene.app.world().resource::<TraversalCounts>();
    (counts.unshared_views, counts.traversed_views)
}

#[test]
fn stock_lists_and_union_match_current_spawn_hide_reveal_layers_bounds_and_despawn() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 2));
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.parent)
            .insert(Visibility::Hidden);
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .insert(RenderLayers::from_layers(&[1, 2]));
        scene
            .app
            .world_mut()
            .get_mut::<Transform>(scene.items[4])
            .unwrap()
            .translation
            .x = 100.0;
        scene
            .app
            .world_mut()
            .get_mut::<Sphere>(scene.items[5])
            .unwrap()
            .center
            .x = 100.0;
        // Unbounded and NoFrustumCulling objects must remain visible offscreen.
        for index in [2, 7] {
            scene
                .app
                .world_mut()
                .get_mut::<Transform>(scene.items[index])
                .unwrap()
                .translation
                .x = 100.0;
        }
    }
    equivalent(&mut stock, &mut shared);
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.parent)
            .insert(Visibility::Inherited);
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .remove::<RenderLayers>();
        scene
            .app
            .world_mut()
            .get_mut::<Transform>(scene.items[4])
            .unwrap()
            .translation
            .x = 0.0;
        scene
            .app
            .world_mut()
            .get_mut::<Sphere>(scene.items[5])
            .unwrap()
            .center
            .x = 0.0;
        scene.app.world_mut().despawn(scene.items[6]);
        let spawned = scene
            .app
            .world_mut()
            .spawn((Item(8), Mesh3d::default(), RenderLayers::layer(1)))
            .id();
        scene.items.push(spawned);
    }
    equivalent(&mut stock, &mut shared);
}

#[test]
fn divergent_frusta_camera_culling_and_inactive_lists_keep_stock_behavior() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    equivalent(&mut stock, &mut shared);
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.cameras[1])
            .insert(frustum(Vec3::X * 100.0));
        scene
            .app
            .world_mut()
            .entity_mut(scene.cameras[2])
            .insert(NoCpuCulling);
        scene
            .app
            .world_mut()
            .get_mut::<Camera>(scene.cameras[3])
            .unwrap()
            .is_active = false;
    }
    let previous = camera_lists(&shared)[3].clone();
    equivalent(&mut stock, &mut shared);
    assert_eq!(camera_lists(&shared)[3], previous);
    assert_eq!(counts(&shared), (4, 4));
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.cameras[1])
            .insert(frustum(Vec3::ZERO));
        scene
            .app
            .world_mut()
            .entity_mut(scene.cameras[2])
            .remove::<NoCpuCulling>();
        scene
            .app
            .world_mut()
            .get_mut::<Camera>(scene.cameras[3])
            .unwrap()
            .is_active = true;
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 2));
}

#[test]
fn visibility_ranges_fall_back_to_actual_view_id_checks_then_resume_sharing() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 2));
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .insert(VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: 20.0..20.0,
                use_aabb: false,
            });
        scene
            .app
            .world_mut()
            .entity_mut(scene.cameras[3])
            .insert(Transform::from_translation(Vec3::X * 100.0));
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 5));
    assert!(
        camera_lists(&shared)[3]
            .values()
            .all(|items| !items.contains(&0))
    );
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .remove::<VisibilityRange>();
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 2));
}

#[derive(Resource, Default)]
struct CameraChanges(Vec<(usize, usize)>);
fn record_changes(
    cameras: Query<(), (With<Camera>, Changed<Camera>)>,
    layers: Query<(), (With<Camera>, Changed<RenderLayers>)>,
    mut changes: ResMut<CameraChanges>,
) {
    changes
        .0
        .push((cameras.iter().count(), layers.iter().count()));
}

#[test]
fn temporary_camera_fields_leave_change_ticks_unchanged_and_keep_viewport_updates() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    for scene in [&mut stock, &mut shared] {
        scene.app.init_resource::<CameraChanges>().add_systems(
            PostUpdate,
            record_changes.after(VisibilitySystems::CheckVisibility),
        );
    }
    equivalent(&mut stock, &mut shared);
    equivalent(&mut stock, &mut shared);
    assert_eq!(
        shared.app.world().resource::<CameraChanges>().0.last(),
        Some(&(0, 0))
    );
    for scene in [&mut stock, &mut shared] {
        for &camera in &scene.cameras {
            scene
                .app
                .world_mut()
                .get_mut::<Camera>(camera)
                .unwrap()
                .viewport = Some(Viewport {
                physical_position: UVec2::new(8, 4),
                physical_size: UVec2::new(320, 200),
                ..default()
            });
            scene
                .app
                .world_mut()
                .entity_mut(camera)
                .insert(frustum(Vec3::X * 100.0));
        }
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(
        stock.app.world().resource::<CameraChanges>().0,
        shared.app.world().resource::<CameraChanges>().0
    );
    assert_eq!(counts(&shared), (5, 2));
}

#[test]
fn missing_leader_layers_and_recreated_cameras_use_current_components() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    equivalent(&mut stock, &mut shared);
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.cameras[0])
            .remove::<RenderLayers>();
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 5));
    for scene in [&mut stock, &mut shared] {
        for camera in scene.cameras.drain(..) {
            scene.app.world_mut().despawn(camera);
        }
        let main = scene
            .app
            .world_mut()
            .spawn((
                Camera::default(),
                WorldCamera,
                frustum(Vec3::ZERO),
                RenderLayers::layer(0),
            ))
            .id();
        let pass = scene
            .app
            .world_mut()
            .spawn((
                Camera::default(),
                ScenePassCamera,
                frustum(Vec3::ZERO),
                RenderLayers::layer(2),
            ))
            .id();
        scene.cameras.extend([main, pass]);
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (2, 1));
}

#[test]
fn ranges_beyond_the_first_32_views_and_camera_no_cpu_flags_match_stock() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    equivalent(&mut stock, &mut shared);
    for scene in [&mut stock, &mut shared] {
        for &camera in &scene.cameras {
            scene
                .app
                .world_mut()
                .entity_mut(camera)
                .insert(NoCpuCulling);
        }
        scene
            .app
            .world_mut()
            .get_mut::<Transform>(scene.items[4])
            .unwrap()
            .translation
            .x = 100.0;
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 2));
    for scene in [&mut stock, &mut shared] {
        for _ in 0..35 {
            let camera = scene
                .app
                .world_mut()
                .spawn((
                    Camera::default(),
                    ScenePassCamera,
                    frustum(Vec3::ZERO),
                    RenderLayers::layer(0),
                ))
                .id();
            scene.cameras.push(camera);
        }
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .insert(VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: 20.0..20.0,
                use_aabb: false,
            });
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (40, 40));
    assert!(
        camera_lists(&shared)
            .iter()
            .any(|classes| classes.values().any(|items| items.contains(&0)))
    );
    assert!(
        camera_lists(&shared)
            .iter()
            .any(|classes| classes.values().all(|items| !items.contains(&0)))
    );
}

struct FallbackClass;

#[test]
fn a_class_introduced_during_stock_fallback_retains_its_empty_extraction_key() {
    let (mut stock, mut shared) = (scene(false), scene(true));
    equivalent(&mut stock, &mut shared);
    let class = TypeId::of::<FallbackClass>();
    for scene in [&mut stock, &mut shared] {
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .insert(VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: 20.0..20.0,
                use_aabb: false,
            });
        scene
            .app
            .world_mut()
            .get_mut::<VisibilityClass>(scene.items[0])
            .unwrap()
            .push(class);
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 5));
    for scene in [&mut stock, &mut shared] {
        assert_eq!(
            scene
                .app
                .world()
                .get::<VisibleEntities>(scene.cameras[0])
                .unwrap()
                .entities
                .get(&class)
                .unwrap(),
            &[scene.items[0]]
        );
        scene
            .app
            .world_mut()
            .get_mut::<VisibilityClass>(scene.items[0])
            .unwrap()
            .retain(|entry| *entry != class);
        scene
            .app
            .world_mut()
            .entity_mut(scene.items[0])
            .remove::<VisibilityRange>();
    }
    equivalent(&mut stock, &mut shared);
    assert_eq!(counts(&shared), (5, 2));
    // Bevy extract_cameras only clears render classes present in this map;
    // get(class)==[] would conceal the difference between absent and empty.
    for scene in [&stock, &shared] {
        assert_eq!(
            scene
                .app
                .world()
                .get::<VisibleEntities>(scene.cameras[0])
                .unwrap()
                .entities
                .get(&class),
            Some(&Vec::new())
        );
    }
}
