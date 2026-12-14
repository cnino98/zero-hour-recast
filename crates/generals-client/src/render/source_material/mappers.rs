//! Shared native vertex-material texture mappers; clones keep their source mapper identity.
use super::{MapperBinding, SourceMaterial};
use bevy::prelude::*;
use generals_assets::w3d::material::LinearMapper;
use num_traits::ToPrimitive;
use std::collections::BTreeMap;

struct Linear {
    rules: LinearMapper,
    offset: [f32; 2],
    sync: u32,
}

impl Linear {
    fn advance(&mut self, sync: u32) -> Vec4 {
        let delta = sync
            .wrapping_sub(self.sync)
            .to_f32()
            .expect("native unsigned milliseconds");
        for axis in 0..2 {
            let rate = self.rules.per_second[axis] * -0.001;
            let change = rate * delta;
            let value = self.offset[axis] + change;
            self.offset[axis] = if self.rules.clamp {
                if value < -self.rules.scale[axis] {
                    -self.rules.scale[axis]
                } else {
                    value.min(self.rules.scale[axis])
                }
            } else {
                value - value.floor()
            };
        }
        self.sync = sync;
        Vec4::new(
            self.rules.scale[0],
            self.rules.scale[1],
            self.offset[0],
            self.offset[1],
        )
    }
}

#[derive(Resource)]
pub struct Mappers {
    entries: Vec<[Option<Linear>; 2]>,
}

impl Mappers {
    /// # Panics
    /// Panics if mapper metadata has no original vertex-material binding.
    pub fn new(parts: &mut [Vec<crate::models::model_render::Part>], sync: u32) -> Self {
        let mut entries = Vec::new();
        for model in parts {
            let mut keys = BTreeMap::new();
            for part in model {
                if part.texture_mappers.iter().all(Option::is_none) {
                    continue;
                }
                let binding = part
                    .binding
                    .as_ref()
                    .expect("original vertex-material mapping");
                let index = *keys
                    .entry((binding.mesh, binding.vertex_material))
                    .or_insert_with(|| {
                        let index = entries.len();
                        entries.push(part.texture_mappers.map(|rules| {
                            rules.map(|rules| Linear {
                                offset: rules.offset,
                                rules,
                                sync,
                            })
                        }));
                        index
                    });
                for (entry, rules) in entries[index].iter_mut().zip(part.texture_mappers) {
                    if entry.is_none()
                        && let Some(rules) = rules
                    {
                        *entry = Some(Linear {
                            offset: rules.offset,
                            rules,
                            sync,
                        });
                    }
                }
                part.material.mapper = Some(MapperBinding {
                    index,
                    freeze_primary: false,
                });
            }
        }
        Self { entries }
    }

    /// # Panics
    /// Panics if a material references an unregistered mapper identity.
    pub fn ghost_material(&self, material: &mut SourceMaterial, sorted: bool) {
        if sorted {
            return;
        }
        let Some(binding) = material.mapper else {
            return;
        };
        let Some(primary) = &self.entries[binding.index][0] else {
            return;
        };
        // W3DGhostObject installs the zero-offset Material_Override. DX8MeshRenderer
        // overrides only stage zero on unsorted meshes, then restores its mapper.
        material
            .mapper
            .as_mut()
            .expect("bound mapper")
            .freeze_primary = true;
        material.parameters.uv_transform =
            Vec4::new(primary.rules.scale[0], primary.rules.scale[1], 0.0, 0.0);
    }
}

/// A scene owns the native vertex-material indices. Assets can outlive that scene
/// while render extraction or a previous mesh handle still retains them.
pub fn retire(world: &mut World) {
    if world.remove_resource::<Mappers>().is_none() {
        return;
    }
    let mut materials = world.resource_mut::<Assets<SourceMaterial>>();
    let bound: Vec<_> = materials
        .iter()
        .filter_map(|(id, material)| material.mapper.is_some().then_some(id))
        .collect();
    for id in bound {
        materials
            .get_mut_untracked(id)
            .expect("enumerated material")
            .mapper = None;
    }
}

pub fn register(app: &mut App) {
    app.add_systems(
        PostUpdate,
        update
            .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
            .run_if(resource_exists::<Mappers>),
    );
}

pub fn update(
    clock: Res<crate::model_animation::Clock>,
    mut mappings: ResMut<Mappers>,
    mut materials: ResMut<Assets<SourceMaterial>>,
    mut events: MessageWriter<AssetEvent<SourceMaterial>>,
    visible: Query<(&ViewVisibility, &MeshMaterial3d<SourceMaterial>)>,
    timings: Option<Res<crate::render::render_performance::Timings>>,
) {
    let _span = timings.map(|timings| timings.into_inner().span("texture_mappers"));
    let sync = clock.into_inner().committed_milliseconds();
    let mut active = vec![[false; 2]; mappings.entries.len()];
    for (visibility, handle) in &visible {
        if !visibility.get() {
            continue;
        }
        let Some(material) = materials.get(&handle.0) else {
            continue;
        };
        let Some(binding) = material.mapper else {
            continue;
        };
        active[binding.index][0] |= !binding.freeze_primary;
        active[binding.index][1] = true;
    }
    let transforms: Vec<[Option<Vec4>; 2]> = mappings
        .entries
        .iter_mut()
        .zip(active)
        .map(|(entry, active)| {
            std::array::from_fn(|stage| {
                if active[stage] {
                    entry[stage].as_mut().map(|mapper| mapper.advance(sync))
                } else {
                    None
                }
            })
        })
        .collect();
    let bound: Vec<_> = materials
        .iter()
        .filter_map(|(id, material)| material.mapper.map(|mapper| (id, mapper)))
        .collect();
    for (id, index) in bound {
        let next = transforms[index.index];
        let material = materials.get(id).expect("enumerated original material");
        let base = if index.freeze_primary {
            material.parameters.uv_transform
        } else {
            next[0].unwrap_or(material.parameters.uv_transform)
        };
        let detail = next[1].unwrap_or(material.parameters.detail_uv_transform);
        if material.parameters.uv_transform != base
            || material.parameters.detail_uv_transform != detail
        {
            // Bounds need AssetEventSystems before visibility. Publish these UV-only
            // changes directly for this frame's render extraction; they do not alter
            // MaterialKey or need AssetChanged-based mesh specialization.
            let material = materials
                .get_mut_untracked(id)
                .expect("enumerated original material");
            material.parameters.uv_transform = base;
            material.parameters.detail_uv_transform = detail;
            events.write(AssetEvent::Modified { id });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn map_change_retires_old_mapper_indices_even_with_a_live_material_handle() {
        let mut world = World::new();
        world.init_resource::<Assets<SourceMaterial>>();
        world.insert_resource(Mappers {
            entries: (0..190).map(|_| [None, None]).collect(),
        });
        let mut old = SourceMaterial::new([0.; 3], [0.; 3], [1.; 3], 1., AlphaMode::Opaque, false);
        old.mapper = Some(MapperBinding {
            index: 189,
            freeze_primary: false,
        });
        let retained = world.resource_mut::<Assets<SourceMaterial>>().add(old);
        retire(&mut world);
        assert!(
            world
                .resource::<Assets<SourceMaterial>>()
                .get(&retained)
                .unwrap()
                .mapper
                .is_none()
        );
        assert!(!world.contains_resource::<Mappers>());
    }

    #[test]
    fn visibility_schedule_publishes_mapper_changes_for_same_frame_extraction() {
        use bevy::{
            asset::{AssetApp, AssetPlugin},
            camera::visibility::{SetViewVisibility, VisibilityPlugin, VisibilitySystems},
        };

        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::transform::TransformPlugin,
            VisibilityPlugin,
        ))
        .init_asset::<SourceMaterial>();
        register(&mut app);
        app.add_systems(
            PostUpdate,
            (|mut visible: Query<(&Visibility, &mut ViewVisibility)>| {
                for (visibility, mut view) in &mut visible {
                    if *visibility == Visibility::Visible {
                        view.set_visible();
                    }
                }
            })
            .in_set(VisibilitySystems::CheckVisibility),
        );
        let rules = LinearMapper {
            scale: [1.0; 2],
            offset: [0.25, 0.0],
            per_second: [0.5, 0.8],
            clamp: false,
        };
        let initial_sync = u32::MAX - 199;
        app.insert_resource(Mappers {
            entries: vec![[
                Some(Linear {
                    rules,
                    offset: rules.offset,
                    sync: initial_sync,
                }),
                None,
            ]],
        })
        .insert_resource(crate::model_animation::Clock::new());
        let mut material =
            SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false);
        material.mapper = Some(MapperBinding {
            index: 0,
            freeze_primary: false,
        });
        material.parameters.uv_transform = Vec4::new(1.0, 1.0, 0.25, 0.0);
        let handle = app
            .world_mut()
            .resource_mut::<Assets<SourceMaterial>>()
            .add(material);
        let entity = app
            .world_mut()
            .spawn((MeshMaterial3d(handle.clone()), Visibility::Hidden))
            .id();
        // The real visibility plugin installs AssetEventSystems -> bounds ->
        // CheckVisibility. Running the production registration detects cycles.
        app.update();
        assert_eq!(
            app.world().resource::<Mappers>().entries[0][0]
                .as_ref()
                .unwrap()
                .sync,
            initial_sync
        );
        let mut events = app
            .world()
            .resource::<Messages<AssetEvent<SourceMaterial>>>()
            .get_cursor_current();
        *app.world_mut().get_mut::<Visibility>(entity).unwrap() = Visibility::Visible;
        app.update();
        let changes: Vec<_> = events
            .read(
                app.world()
                    .resource::<Messages<AssetEvent<SourceMaterial>>>(),
            )
            .collect();
        assert!(matches!(changes.as_slice(), [AssetEvent::Modified { id }] if *id == handle.id()));
        let material = app
            .world()
            .resource::<Assets<SourceMaterial>>()
            .get(&handle)
            .unwrap();
        assert!((material.parameters.uv_transform.z - 0.15).abs() < 0.000_001);
        assert!((material.parameters.uv_transform.w - 0.84).abs() < 0.000_001);
        // No delayed queued event and no duplicate event for unchanged uniforms.
        app.update();
        assert_eq!(
            events
                .read(
                    app.world()
                        .resource::<Messages<AssetEvent<SourceMaterial>>>()
                )
                .count(),
            0
        );
    }

    #[test]
    fn shared_vertex_material_registers_detail_mapper_when_a_later_pass_first_uses_it() {
        use crate::models::model_render::{Part, PartBinding, RenderOrder};
        use bevy::{asset::RenderAssetUsages, render::render_resource::PrimitiveTopology};
        let rules = LinearMapper {
            scale: [1.0; 2],
            offset: [0.0; 2],
            per_second: [0.25, 0.5],
            clamp: false,
        };
        let part = |detail: bool| Part {
            rigid_mesh: None,
            submission: None,
            light_bounds: None,
            order: RenderOrder::ordinary(),
            mesh: Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            ),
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
            binding: Some(PartBinding {
                vertex_material: 0,
                linear_mapper: Some(rules),
                mesh: 0,
                pass: 0,
                vertices: Vec::new(),
            }),
            texture_mappers: [Some(rules), detail.then_some(rules)],
        };
        let mut parts = vec![vec![part(false), part(true)]];
        let mappings = Mappers::new(&mut parts, 100);
        let identity = parts[0][0].material.mapper.unwrap().index;
        assert_eq!(parts[0][1].material.mapper.unwrap().index, identity);
        assert_eq!(mappings.entries.len(), 1);
        assert!(mappings.entries[identity][1].is_some());
        assert_eq!(mappings.entries[identity][1].as_ref().unwrap().sync, 100);
    }

    #[test]
    fn invisible_mappers_retain_clock_and_ghost_zeroes_primary_while_detail_continues() {
        let rules = LinearMapper {
            scale: [1.0, 2.0],
            offset: [0.25, 0.0],
            per_second: [0.5, 0.8],
            clamp: false,
        };
        let initial_sync = u32::MAX - 199;
        let mappings = Mappers {
            entries: vec![[
                Some(Linear {
                    rules,
                    offset: rules.offset,
                    sync: initial_sync,
                }),
                Some(Linear {
                    rules,
                    offset: rules.offset,
                    sync: initial_sync,
                }),
            ]],
        };
        let mut live =
            SourceMaterial::new([1.0; 3], [1.0; 3], [0.0; 3], 1.0, AlphaMode::Opaque, false);
        live.mapper = Some(MapperBinding {
            index: 0,
            freeze_primary: false,
        });
        live.parameters.uv_transform = Vec4::new(1.0, 2.0, 0.25, 0.0);
        let mut ghost = live.clone();
        mappings.ghost_material(&mut ghost, false);
        assert!(ghost.mapper.unwrap().freeze_primary);
        assert_eq!(ghost.parameters.uv_transform, Vec4::new(1.0, 2.0, 0.0, 0.0));
        let mut sorted = live.clone();
        mappings.ghost_material(&mut sorted, true);
        assert!(!sorted.mapper.unwrap().freeze_primary);
        assert_eq!(sorted.parameters.uv_transform, live.parameters.uv_transform);
        let mut materials = Assets::default();
        let live = materials.add(live);
        let ghost = materials.add(ghost);
        let mut world = World::new();
        world.insert_resource(materials);
        world.insert_resource(mappings);
        world.insert_resource(crate::model_animation::Clock::new());
        world.init_resource::<Messages<AssetEvent<SourceMaterial>>>();
        let original = world
            .spawn((MeshMaterial3d(live), ViewVisibility::HIDDEN))
            .id();
        let frozen = world
            .spawn((MeshMaterial3d(ghost.clone()), ViewVisibility::HIDDEN))
            .id();
        world.run_system_once(update).unwrap();
        assert!(
            world.resource::<Mappers>().entries[0]
                .iter()
                .flatten()
                .all(|mapper| mapper.sync == initial_sync)
        );
        *world.get_mut::<ViewVisibility>(frozen).unwrap() = ViewVisibility::VISIBLE;
        world.run_system_once(update).unwrap();
        let mapping = &world.resource::<Mappers>().entries[0];
        assert_eq!(mapping[0].as_ref().unwrap().sync, initial_sync);
        assert_eq!(mapping[1].as_ref().unwrap().sync, 0);
        let material = world
            .resource::<Assets<SourceMaterial>>()
            .get(&ghost)
            .unwrap();
        assert_eq!(
            material.parameters.uv_transform,
            Vec4::new(1.0, 2.0, 0.0, 0.0)
        );
        assert!((material.parameters.detail_uv_transform.z - 0.15).abs() < 0.000_001);
        assert!((material.parameters.detail_uv_transform.w - 0.84).abs() < 0.000_001);
        *world.get_mut::<ViewVisibility>(original).unwrap() = ViewVisibility::VISIBLE;
        world.run_system_once(update).unwrap();
        assert_eq!(
            world.resource::<Mappers>().entries[0][0]
                .as_ref()
                .unwrap()
                .sync,
            0
        );
        let material = world
            .resource::<Assets<SourceMaterial>>()
            .get(&ghost)
            .unwrap();
        assert_eq!(
            material.parameters.uv_transform,
            Vec4::new(1.0, 2.0, 0.0, 0.0)
        );
    }

    #[test]
    fn original_linear_mapper_uses_negative_millisecond_rate_and_wraps_both_stages() {
        let mut mapper = Linear {
            rules: LinearMapper {
                scale: [1.0, 2.0],
                offset: [0.25, 0.0],
                per_second: [0.5, 0.8],
                clamp: false,
            },
            offset: [0.25, 0.0],
            sync: u32::MAX - 99,
        };
        let transformed = mapper.advance(100);
        assert!((transformed.z - 0.15).abs() < 0.000_001);
        assert!((transformed.w - 0.84).abs() < 0.000_001);
        assert_eq!(mapper.advance(100), transformed);
        mapper.rules.clamp = true;
        let clamped = mapper.advance(10_100);
        assert_eq!(
            [clamped.z, clamped.w].map(f32::to_bits),
            [-1.0_f32, -2.0].map(f32::to_bits)
        );
    }
}
