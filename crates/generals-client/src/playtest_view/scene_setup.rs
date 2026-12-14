//! Scene entities, world materials, tree buffers and pass-camera setup.
use super::{
    ALPHA_TEST_THRESHOLD, Arc, BTreeMap, BlendState, Camera3dDepthLoadOp, CameraOutputMode,
    Geometry, Lighting, Models, NoIndirectDrawing, PreparedPart, RenderLayers, SOURCE_TO_RENDER,
    ScenePassCamera, SetupAssets, SourceMaterial, SupplyVisual, Terrain, Tonemapping, WorldCamera,
    WorldObjects, WorldPlacement, ghosts, model_render, placement_preview, prepared_materials,
    prepared_meshes, source_texture,
};
use crate::models::model_shadows;
use crate::render::sorted_view;
use crate::render::source_material;
use crate::world::supply_presentation;
use bevy::prelude::*;

pub fn setup(
    mut commands: Commands,
    assets: SetupAssets,
    mut models: ResMut<Models>,
    objects: Res<WorldObjects>,
    terrain: Res<Terrain>,
    clock: Option<Res<crate::model_animation::Clock>>,
) {
    let SetupAssets {
        mut meshes,
        mut source_materials,
        mut images,
    } = assets;
    let objects = objects.into_inner();
    let terrain = terrain.into_inner();
    let (textures, owner_textures) = models.take_texture_handles(&mut commands, &mut images);
    setup_tree_buffer(&mut commands, &mut models, objects, terrain);
    let mut model_parts = std::mem::take(&mut models.parts);
    commands.insert_resource(source_material::mappers::Mappers::new(
        &mut model_parts,
        clock.map_or(0, |clock| clock.into_inner().committed_milliseconds()),
    ));
    let static_levels: std::collections::BTreeSet<_> = model_parts
        .iter()
        .flatten()
        .filter_map(|part| part.order.static_level())
        .collect();
    let terrain_parts = std::mem::take(&mut models.terrain);
    let road_parts = std::mem::take(&mut models.roads);
    let colors = &models.colors;
    let mut prepared_materials = prepared_materials::Cache::new();
    let mut prepare = |part| {
        prepare_part(
            part,
            &textures,
            &owner_textures,
            colors,
            &mut meshes,
            &mut source_materials,
            &mut prepared_materials,
        )
    };

    let noise =
        source_material::terrain::NOISE_TEXTURES.map(|name| textures[&(name.into(), 0)].clone());
    let mut shroud_meshes = Vec::new();
    for (index, mut part) in terrain_parts.into_iter().enumerate() {
        part.material.noise = noise.clone().map(Some);
        let base = matches!(part.material.alpha_mode, AlphaMode::Opaque);
        let part = prepare(part);
        if base {
            shroud_meshes.push(part.mesh.clone());
        }
        commands.spawn((
            Mesh3d(part.mesh),
            MeshMaterial3d(part.materials[0].clone()),
            crate::world::terrain::changes::Surface(index),
        ));
    }
    for mut part in road_parts {
        part.material.noise = noise.clone().map(Some);
        let part = prepare(part);
        commands.spawn((
            crate::world::terrain::changes::Road,
            Mesh3d(part.mesh),
            MeshMaterial3d(part.materials[0].clone()),
            RenderLayers::layer(11),
            bevy::camera::visibility::NoFrustumCulling,
        ));
    }
    let handles: Vec<Vec<_>> = model_parts
        .into_iter()
        .map(|parts| parts.into_iter().map(&mut prepare).collect())
        .collect();
    let shroud = source_materials.add(source_material::terrain::shroud_material());
    for mesh in shroud_meshes {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(shroud.clone()),
            RenderLayers::layer(source_material::terrain::SHROUD),
        ));
    }
    spawn_world_objects(
        &mut commands,
        objects,
        &handles,
        &mut source_materials,
        &shroud,
        Some(&noise[0]),
    );
    let noise_passes = source_materials
        .iter()
        .filter_map(|(id, material)| (material.noise[0].as_ref() == Some(&noise[0])).then_some(id))
        .collect();
    commands.insert_resource(source_material::terrain::Noise::new(noise_passes));
    commands.insert_resource(placement_preview::Previews::new(models.placement_opacity));
    commands.insert_resource(Geometry {
        colors: colors.iter().map(|color| color.map(f32::to_bits)).collect(),
        models: handles,
        generation: u32::MAX,
        spawned: 0,
    });
    commands.remove_resource::<Models>();
    cameras(&mut commands, &static_levels);
}

pub(super) type TextureHandles<T> = BTreeMap<(String, u16), T>;
impl Models {
    fn take_texture_handles(
        &mut self,
        commands: &mut Commands,
        images: &mut Assets<Image>,
    ) -> (
        TextureHandles<Handle<Image>>,
        TextureHandles<Vec<Handle<Image>>>,
    ) {
        let mut texture_levels = source_texture::levels::Textures::default();
        let textures: BTreeMap<_, _> = std::mem::take(&mut self.textures)
            .into_iter()
            .map(|(key, image)| {
                let handle = texture_levels.add(images, &key, image);
                (key, handle)
            })
            .collect();
        let owner_textures: BTreeMap<_, _> = std::mem::take(&mut self.owner_textures)
            .into_iter()
            .map(|(key, pair)| {
                let handles = pair
                    .into_iter()
                    .map(|image| texture_levels.add(images, &key, image))
                    .collect();
                (key, handles)
            })
            .collect();
        commands.insert_resource(texture_levels);
        (textures, owner_textures)
    }
}

pub(super) fn setup_tree_buffer(
    commands: &mut Commands,
    models: &mut Models,
    objects: &WorldObjects,
    terrain: &Terrain,
) {
    prepare_tree_materials(models, objects);
    let lighting = &models.tree_lighting;
    let tree_lighting = crate::world::tree_buffer::Lighting {
        ambient: lighting.ambient,
        colors: std::array::from_fn(|index| lighting.lights[index].0),
        directions: std::array::from_fn(|index| lighting.lights[index].1),
    };
    commands.insert_resource(crate::world::tree_buffer::Trees::new(
        terrain.tree_bounds(),
        tree_lighting,
    ));
}

pub(super) fn prepare_tree_materials(models: &mut Models, objects: &WorldObjects) {
    for object in &objects.0 {
        if object.tree {
            for part in &mut models.parts[object.model_index] {
                // W3DTreeBuffer::doLighting uses full ambient/diffuse and post-light DCG.
                part.material.parameters.ambient = Vec4::ONE;
                part.material.parameters.diffuse = Vec4::ONE;
                part.material.parameters.vertex_diffuse = 2;
                part.material.parameters.alpha_test = ALPHA_TEST_THRESHOLD;
                part.material.alpha_mode = AlphaMode::Mask(ALPHA_TEST_THRESHOLD);
                part.material.double_sided = true;
                part.material.depth_write = true;
            }
        }
    }
}

pub(super) fn spawn_world_objects(
    commands: &mut Commands,
    objects: &WorldObjects,
    handles: &[Vec<PreparedPart>],
    materials: &mut Assets<SourceMaterial>,
    shroud: &Handle<SourceMaterial>,
    cloud: Option<&Handle<Image>>,
) {
    let mut bridge_materials = BTreeMap::new();
    for (index, object) in objects.0.iter().enumerate() {
        if object.tree {
            continue;
        }
        let mut entity = commands.spawn((
            WorldPlacement(index),
            Transform::from_translation(source_position(object.position))
                .with_rotation(Quat::from_rotation_y(object.angle))
                .with_scale(Vec3::splat(sorted_view::source_scale(object.scale))),
            sorted_view::SourceScale(object.scale),
            Visibility::Visible,
        ));
        if let Some(index) = object.native_object {
            entity.insert(ghosts::NativeWorld::new(index));
            if object.prop_radius.is_none() && !object.terrain_bridge {
                entity.insert(model_shadows::WorldCaster {
                    index,
                    model: object.model_index,
                });
            }
        }
        if object.tree || object.prop_radius.is_some() {
            entity.insert(crate::world::scenery_clear::Scenery::new(index));
        }
        if let Some(supply) = object.supply {
            entity.insert(SupplyVisual(supply));
        }
        if object.animation.is_some() {
            entity.insert(crate::model_animation::WorldPlayer::new(
                object.model_index,
                object.supply,
            ));
            continue;
        }
        let instance = sorted_view::RenderInstance::new();
        entity.with_children(|parent| {
            for part in &handles[object.model_index] {
                let material = if object.terrain_bridge {
                    bridge_materials
                        .entry(part.materials[0].id())
                        .or_insert_with(|| {
                            let mut material = materials
                                .get(&part.materials[0])
                                .expect("prepared bridge material")
                                .clone();
                            material.parameters.shroud_mode = 1;
                            material.noise[0] = cloud.cloned();
                            materials.add(material)
                        })
                        .clone()
                } else {
                    part.materials[0].clone()
                };
                if object.terrain_bridge {
                    parent.spawn((
                        Mesh3d(part.mesh.clone()),
                        MeshMaterial3d(shroud.clone()),
                        RenderLayers::from_layers(&[source_material::terrain::BRIDGE_SHROUD]),
                    ));
                }
                let mut child = parent.spawn((
                    instance.clone(),
                    Mesh3d(part.mesh.clone()),
                    MeshMaterial3d(material),
                    RenderLayers::layer(if object.terrain_bridge {
                        source_material::terrain::BRIDGE
                    } else {
                        part.order.layer(1.0)
                    }),
                ));
                if !object.terrain_bridge {
                    child.insert(part.order);
                    if object.native_object.is_some()
                        && object.prop_radius.is_none()
                        && let Some(binding) = &part.binding
                    {
                        child.insert(model_shadows::StaticShadowPart(binding.mesh));
                    }
                }
                if object.supply.is_some() && part.pickable {
                    child.insert(model_render::Pickable);
                }
                if let Some(submission) = &part.submission {
                    child.insert(submission.clone());
                }
                if let (Some(source), Some(draw), Some(binding)) =
                    (object.supply, &object.supply_draw, &part.binding)
                {
                    supply_presentation::attach(&mut child, source, draw, binding.mesh);
                }
            }
        });
    }
}

pub(super) fn cameras(commands: &mut Commands, static_levels: &std::collections::BTreeSet<u8>) {
    // Select Bevy's direct draw path at spawn; CPU visibility and GPU mesh
    // uniform preprocessing remain enabled for every original 3D scene pass.
    commands.spawn((
        Camera3d::default(),
        // OptionPreferences::getAntiAliasing defaults to NONE when absent.
        Msaa::Off,
        NoIndirectDrawing,
        bevy::camera::CompositingSpace::Srgb,
        WorldCamera,
        Tonemapping::None,
        Transform::default(),
        RenderLayers::layer(0),
    ));
    // W3DScene renders waypoint feedback after terrain and before drawables.
    // Bevy shares the target's depth texture; later passes preserve its contents.
    // RTS3DScene::Flush: opaque/occluded objects, tree decals, trees, static lists.
    let mut layers = vec![11];
    layers.extend(source_material::terrain::PASSES);
    layers.extend([model_shadows::DECAL_LAYER, 1, 2, 12, 13]);
    layers.extend(
        static_levels
            .iter()
            .rev()
            .filter(|&&level| level >= 2)
            .map(|&level| 16 + usize::from(level)),
    );
    layers.extend([5, 6]);
    if static_levels.contains(&1) {
        layers.push(17);
    }
    layers.extend([8, 7, 9, 4, 3, 10]);
    let final_pass = layers.len() - 1;
    for (index, layer) in layers.into_iter().enumerate() {
        let order = isize::try_from(index + 1).expect("bounded original scene passes");
        let mut pass = commands.spawn((
            Camera3d {
                depth_load_op: Camera3dDepthLoadOp::Load,
                depth_texture_usages: if layer == 13 {
                    (bevy::render::render_resource::TextureUsages::RENDER_ATTACHMENT
                        | bevy::render::render_resource::TextureUsages::TEXTURE_BINDING)
                        .into()
                } else {
                    Camera3d::default().depth_texture_usages
                },
            },
            // All scene passes must share the world's color/depth sample count.
            Msaa::Off,
            Camera {
                order,
                clear_color: ClearColorConfig::None,
                // All 3D passes share the intermediate color/depth textures.
                // WorldCamera retains the initial window clear; only the final
                // scene pass needs to copy the accumulated framebuffer again.
                output_mode: if index == final_pass {
                    // Native water uses framebuffer alpha as scratch data;
                    // replace the output rather than compositing by that alpha.
                    CameraOutputMode::Write {
                        blend_state: Some(BlendState::REPLACE),
                        clear_color: ClearColorConfig::None,
                    }
                } else {
                    CameraOutputMode::Skip
                },
                ..default()
            },
            bevy::camera::CompositingSpace::Srgb,
            ScenePassCamera,
            NoIndirectDrawing,
            Tonemapping::None,
            Transform::default(),
            RenderLayers::from_layers(&[layer]),
        ));
        if layer == source_material::terrain::SHROUD {
            pass.insert(crate::render::occlusion::OcclusionPreparePass);
        } else if layer == 2 {
            pass.insert(crate::render::occlusion::OcclusionResolvePass);
        }
        if layer == 13 {
            pass.insert(crate::models::model_shadow_volume::ShadowVolumePass);
        }
    }
}

pub(super) type ScenePassFilter = (With<ScenePassCamera>, Without<WorldCamera>);

pub fn sync_pass_cameras(
    main: Single<(&Transform, Ref<Projection>, &Camera), With<WorldCamera>>,
    mut passes: Query<(&mut Transform, &mut Projection, &mut Camera), ScenePassFilter>,
) {
    let (main_transform, main_projection, main_camera) = main.into_inner();
    for (mut transform, mut projection, mut camera) in &mut passes {
        transform.set_if_neq(*main_transform);
        if projection.is_added() || main_projection.is_changed() {
            projection.clone_from(&main_projection);
        }
        let same_viewport = match (&camera.viewport, &main_camera.viewport) {
            (None, None) => true,
            (Some(current), Some(main)) => {
                current.physical_position == main.physical_position
                    && current.physical_size == main.physical_size
                    && current.depth.start.to_bits() == main.depth.start.to_bits()
                    && current.depth.end.to_bits() == main.depth.end.to_bits()
            }
            _ => false,
        };
        if !same_viewport {
            camera.viewport.clone_from(&main_camera.viewport);
        }
    }
}

pub(super) fn prepare_part(
    part: model_render::Part,
    textures: &BTreeMap<(String, u16), Handle<Image>>,
    owner_textures: &BTreeMap<(String, u16), Vec<Handle<Image>>>,
    colors: &[[f32; 3]],
    meshes: &mut Assets<Mesh>,
    source_materials: &mut Assets<SourceMaterial>,
    prepared_materials: &mut prepared_materials::Cache,
) -> PreparedPart {
    let mut material = part.material;
    material.texture = part
        .texture
        .as_ref()
        .and_then(|key| textures.get(key).cloned());
    material.detail_texture = part
        .detail_texture
        .as_ref()
        .and_then(|key| textures.get(key).cloned());
    let neutral = prepared_materials.add(material.clone(), source_materials);
    let mut materials = vec![neutral; colors.len() + 1];
    for owner in 0..colors.len() {
        let texture = part
            .texture
            .as_ref()
            .and_then(|key| owner_textures.get(key));
        if part.house_color || texture.is_some() {
            let mut owned = material.clone();
            if part.house_color {
                owned.parameters.ambient = Vec3::from_array(colors[owner]).extend(0.0);
                let opacity = owned.parameters.diffuse.w;
                owned.parameters.diffuse = Vec3::from_array(colors[owner]).extend(opacity);
            }
            if let Some(texture) = texture {
                owned.texture = Some(texture[owner].clone());
            }
            materials[owner + 1] = prepared_materials.add(owned, source_materials);
        }
    }
    // Keep animation-state prototypes available for pose/binding work without
    // allocating GPU buffers for models that have never been instantiated.
    let mut mesh = part.mesh;
    mesh.asset_usage = bevy::asset::RenderAssetUsages::MAIN_WORLD;
    let rigid_mesh = part.rigid_mesh.map(prepared_meshes::RigidMesh::new);
    PreparedPart {
        rigid_mesh,
        light_bounds: part.light_bounds,
        submission: part.submission,
        order: part.order,
        binding: part.binding.map(Arc::new),
        pickable: part.pickable,
        mesh: meshes.add(mesh),
        materials,
    }
}

pub(super) fn apply_lighting(material: &mut SourceMaterial, lighting: &Lighting) {
    material.parameters.scene_ambient = Vec3::from_array(lighting.ambient).extend(0.0);
    for (index, &(color, direction)) in lighting.lights.iter().enumerate() {
        material.parameters.light_color[index] = Vec3::from_array(color).extend(0.0);
        material.parameters.light_direction[index] =
            Vec3::new(direction[0], direction[2], -direction[1])
                .normalize_or_zero()
                .extend(0.0);
    }
}

pub(super) fn source_position(position: [f32; 3]) -> Vec3 {
    Vec3::new(
        position[0] * SOURCE_TO_RENDER,
        position[2] * SOURCE_TO_RENDER,
        -position[1] * SOURCE_TO_RENDER,
    )
}
