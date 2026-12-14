//! Upload a prepared original model only when an actual drawable uses it.
use bevy::{asset::RenderAssetUsages, prelude::*};
use std::sync::OnceLock;

/// One native local FVF mesh, created only when a live rigid drawable binds it.
pub(super) struct RigidMesh {
    source: generals_assets::w3d::SharedRigidGeometry,
    handle: OnceLock<Handle<Mesh>>,
}

impl RigidMesh {
    #[cfg(local_validation)]
    pub(super) fn is_bound(&self) -> bool {
        self.handle.get().is_some()
    }

    pub(super) const fn new(source: generals_assets::w3d::SharedRigidGeometry) -> Self {
        Self {
            source,
            handle: OnceLock::new(),
        }
    }

    pub(super) fn bind(
        &self,
        prototype: &Handle<Mesh>,
        binding: &crate::models::model_render::PartBinding,
        meshes: &mut Assets<Mesh>,
    ) -> Option<Handle<Mesh>> {
        if let Some(handle) = self.handle.get() {
            return Some(handle.clone());
        }
        let template = meshes.get(prototype)?.clone();
        let local =
            crate::models::model_render::rigid_part_mesh(template, &self.source, &binding.vertices);
        Some(self.handle.get_or_init(|| meshes.add(local)).clone())
    }
}

pub fn upload_used(
    instances: Query<
        &Mesh3d,
        (
            Changed<Mesh3d>,
            Without<crate::effects::particles::ParticleVisual>,
        ),
    >,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for instance in &instances {
        if meshes
            .get(&instance.0)
            .is_some_and(|mesh| !mesh.asset_usage.contains(RenderAssetUsages::RENDER_WORLD))
        {
            meshes
                .get_mut(&instance.0)
                .expect("existing drawable mesh")
                .asset_usage
                .insert(RenderAssetUsages::RENDER_WORLD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{models::model_render, render::source_material::SourceMaterial};
    use bevy::{
        app::SubApp,
        asset::{AssetEventSystems, AssetPlugin},
        render::{
            ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup,
            mesh::RenderMesh,
            render_asset::{ExtractedAssets, RenderAssetPlugin},
            render_resource::PrimitiveTopology,
        },
    };
    use std::collections::BTreeMap;

    fn extraction_app() -> App {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<SourceMaterial>()
            .add_systems(PostUpdate, upload_used.before(AssetEventSystems));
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
        let result = std::mem::take(
            &mut render
                .world_mut()
                .resource_mut::<ExtractedAssets<RenderMesh>>()
                .extracted,
        );
        app.insert_sub_app(RenderApp, render);
        result
    }

    #[test]
    fn unused_model_states_stay_cpu_only_and_first_drawable_uploads_exact_mesh() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .add_systems(PostUpdate, upload_used.before(AssetEventSystems));
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[1.0, -0.0, 3.0]; 3]);
        let bytes = mesh.create_packed_vertex_buffer_data();
        let handles: Vec<_> = (0..4_000)
            .map(|_| {
                app.world_mut()
                    .resource_mut::<Assets<Mesh>>()
                    .add(mesh.clone())
            })
            .collect();
        app.update();
        assert!(
            app.world()
                .resource::<Assets<Mesh>>()
                .iter()
                .all(|(_, mesh)| { mesh.asset_usage == RenderAssetUsages::MAIN_WORLD })
        );
        let actor = app.world_mut().spawn(Mesh3d(handles[9].clone())).id();
        app.update();
        let modified: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<AssetEvent<Mesh>>>()
            .drain()
            .filter_map(|event| match event {
                AssetEvent::Modified { id } => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(modified, [handles[9].id()]);
        let assets = app.world().resource::<Assets<Mesh>>();
        assert_eq!(
            assets.get(&handles[9]).unwrap().asset_usage,
            RenderAssetUsages::default()
        );
        assert_eq!(
            assets
                .get(&handles[9])
                .unwrap()
                .create_packed_vertex_buffer_data(),
            bytes
        );
        assert_eq!(
            assets.get(&handles[10]).unwrap().asset_usage,
            RenderAssetUsages::MAIN_WORLD
        );
        app.update();
        assert!(
            !app.world_mut()
                .resource_mut::<Messages<AssetEvent<Mesh>>>()
                .drain()
                .any(|event| matches!(event, AssetEvent::Modified { .. }))
        );
        // A model swap on an existing drawable must upload the replacement too.
        app.world_mut()
            .entity_mut(actor)
            .insert(Mesh3d(handles[10].clone()));
        app.update();
        assert!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&handles[10])
                .unwrap()
                .asset_usage
                .contains(RenderAssetUsages::RENDER_WORLD)
        );
    }

    #[test]
    fn real_mesh_extraction_admits_bound_catalog_states_and_animated_clones_once() {
        let mut app = extraction_app();
        let mut handles = Vec::new();
        for _ in 0..2 {
            let mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[1.0, -0.0, 3.0]; 3]);
            let part = model_render::Part {
                rigid_mesh: None,
                submission: None,
                light_bounds: None,
                order: model_render::RenderOrder::ordinary(),
                mesh,
                material: SourceMaterial::new(
                    [1.0; 3],
                    [1.0; 3],
                    [0.0; 3],
                    1.0,
                    AlphaMode::Opaque,
                    false,
                ),
                texture: None,
                detail_texture: None,
                texture_extent: None,
                house_color: false,
                pickable: false,
                binding: None,
                texture_mappers: [None, None],
            };
            let handle = app
                .world_mut()
                .resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                    let mut materials = world.resource_mut::<Assets<SourceMaterial>>();
                    super::super::prepare_part(
                        part,
                        &BTreeMap::new(),
                        &BTreeMap::new(),
                        &[],
                        &mut meshes,
                        &mut materials,
                        &mut super::super::prepared_materials::Cache::new(),
                    )
                    .mesh
                });
            handles.push(handle);
        }
        let mut animated = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(&handles[0])
            .unwrap()
            .clone();
        animated.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[7.0, -0.0, 13.0]; 3]);
        let expected = animated.create_packed_vertex_buffer_data();
        let animated = app.world_mut().resource_mut::<Assets<Mesh>>().add(animated);
        assert!(extract(&mut app).is_empty());

        let actor = app.world_mut().spawn(Mesh3d(handles[0].clone())).id();
        app.world_mut().spawn(Mesh3d(handles[0].clone()));
        let extracted = extract(&mut app);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].0, handles[0].id());
        assert!(extract(&mut app).is_empty());

        app.world_mut().get_mut::<Mesh3d>(actor).unwrap().0 = handles[1].clone();
        let extracted = extract(&mut app);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].0, handles[1].id());

        app.world_mut().spawn(Mesh3d(animated.clone()));
        let extracted = extract(&mut app);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].0, animated.id());
        assert_eq!(extracted[0].1.create_packed_vertex_buffer_data(), expected);
        assert_eq!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&animated)
                .unwrap()
                .create_packed_vertex_buffer_data(),
            expected
        );
    }

    fn rigid_part(source: &generals_assets::w3d::SharedRigidGeometry) -> model_render::Part {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[99.0; 3]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.25, 0.75]; 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.5, 0.25, 1.0, 0.75]; 3]);
        model_render::Part {
            mesh,
            rigid_mesh: Some(source.clone()),
            submission: None,
            light_bounds: None,
            order: model_render::RenderOrder::ordinary(),
            material: SourceMaterial::new(
                [0.0; 3],
                [1.0; 3],
                [0.0; 3],
                1.0,
                AlphaMode::Opaque,
                false,
            ),
            texture: None,
            detail_texture: None,
            texture_extent: None,
            house_color: true,
            pickable: true,
            binding: Some(model_render::PartBinding {
                mesh: 0,
                pass: 0,
                vertex_material: 0,
                linear_mapper: None,
                vertices: vec![2, 0, 1],
            }),
            texture_mappers: [None, None],
        }
    }

    fn lazy_rigid_scene() -> (App, Vec<u8>) {
        let mut app = extraction_app();
        let source = generals_assets::w3d::SharedRigidGeometry {
            positions: vec![[10.0, 20.0, 30.0], [-10.0, -20.0, -30.0], [2.0, 3.0, 4.0]].into(),
            normals: Some(vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].into()),
        };
        let part = rigid_part(&source);
        let mut expected = part.mesh.clone();
        expected.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.2, 0.4, -0.3], [1.0, 3.0, -2.0], [-1.0, -3.0, 2.0]],
        );
        expected.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![[0.0, 1.0, -0.0], [1.0, 0.0, -0.0], [0.0, 0.0, -1.0]],
        );
        let expected = expected.create_packed_vertex_buffer_data();
        drop(part);
        let mut cache = super::super::prepared_materials::Cache::new();
        let colors = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let models = app
            .world_mut()
            .resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                let mut materials = world.resource_mut::<Assets<SourceMaterial>>();
                (0..4_000)
                    .map(|_| {
                        let part = rigid_part(&source);
                        vec![super::super::prepare_part(
                            part,
                            &BTreeMap::new(),
                            &BTreeMap::new(),
                            &colors,
                            &mut meshes,
                            &mut materials,
                            &mut cache,
                        )]
                    })
                    .collect()
            });
        app.insert_resource(super::super::Geometry {
            colors: colors.map(|color| color.map(f32::to_bits)).into(),
            models,
            generation: 0,
            spawned: 0,
        });
        assert_eq!(std::sync::Arc::strong_count(&source.positions), 4_001);
        (app, expected)
    }

    fn bind_rigid(app: &mut App, owner: usize) -> Entity {
        use bevy::ecs::system::RunSystemOnce;
        app.world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      geometry: Res<super::super::Geometry>,
                      mut meshes: ResMut<Assets<Mesh>>| {
                    let root = commands.spawn(Visibility::Inherited).id();
                    let matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];
                    let frame = crate::model_animation::Frame {
                        supply: None,
                        height_offset: 0.0,
                        meshes: Some(vec![generals_assets::w3d::MeshPose {
                            rigid_transform: Some(matrix),
                            model_offset: [0.0; 3],
                            bound_transform: matrix,
                            positions: Vec::new(),
                            normals: None,
                            visible: true,
                        }]),
                    };
                    geometry.spawn_unit_parts(
                        &mut commands,
                        root,
                        9,
                        Some(owner),
                        &mut meshes,
                        &frame,
                    );
                    root
                },
            )
            .unwrap()
    }

    #[test]
    fn local_rigid_meshes_are_lazy_shared_across_owners_and_survive_catalog_retirement() {
        let (mut app, expected) = lazy_rigid_scene();
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 4_000);
        assert!(extract(&mut app).is_empty());
        let first = bind_rigid(&mut app, 0);
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 4_001);
        let first = app.world().get::<Children>(first).unwrap()[0];
        let handle = app.world().get::<Mesh3d>(first).unwrap().0.clone();
        let extracted = extract(&mut app);
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].0, handle.id());
        assert_eq!(extracted[0].1.create_packed_vertex_buffer_data(), expected);
        let second = bind_rigid(&mut app, 1);
        let second = app.world().get::<Children>(second).unwrap()[0];
        assert_eq!(app.world().get::<Mesh3d>(second).unwrap().0, handle);
        assert_ne!(
            app.world()
                .get::<MeshMaterial3d<SourceMaterial>>(first)
                .unwrap()
                .0,
            app.world()
                .get::<MeshMaterial3d<SourceMaterial>>(second)
                .unwrap()
                .0
        );
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 4_001);
        assert!(extract(&mut app).is_empty());
        // Exercise the same strong-handle retention used by frozen ghosts.
        let frozen = app.world_mut().spawn(Mesh3d(handle.clone())).id();
        drop(handle);
        app.world_mut().remove_resource::<super::super::Geometry>();
        app.world_mut().entity_mut(first).despawn();
        app.world_mut().entity_mut(second).despawn();
        assert!(extract(&mut app).is_empty());
        let retained = &app.world().get::<Mesh3d>(frozen).unwrap().0;
        assert_eq!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(retained)
                .unwrap()
                .create_packed_vertex_buffer_data(),
            expected
        );
    }
}
