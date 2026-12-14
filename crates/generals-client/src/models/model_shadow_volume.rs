//! SH 2bfaea60 `W3DVolumetricShadow`: original rigid silhouette walls and stencil.
use crate::{
    content::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER},
    model_animation::{AnimatedPart, Animations},
    models::model_shadows::Casters,
    playtest_view::WorldCamera,
    world::terrain::Terrain,
};
use bevy::{
    asset::embedded_asset,
    prelude::*,
    render::extract_component::{ExtractComponent, ExtractComponentPlugin},
};
use num_traits::ToPrimitive;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
mod geometry;
#[cfg(all(test, local_validation))]
pub mod gpu_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/model_shadow_volume/gpu_tests.rs"
    ));
}
mod render;
mod terrain;
#[cfg(test)]
mod tests;

/// Place on the source DoShadows(TRUE) camera, after trees, before static lists.
#[derive(Component, Clone, ExtractComponent)]
pub struct ShadowVolumePass;

pub struct ShadowVolumePlugin;
impl Plugin for ShadowVolumePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "model_shadow_volume.wgsl");
        app.add_plugins(ExtractComponentPlugin::<ShadowVolumePass>::default())
            .init_resource::<Frame>()
            .init_resource::<Cache>()
            .add_systems(
                PostUpdate,
                update
                    .after(crate::models::model_shadows::update)
                    .after(crate::models::model_render::update_rigid_meshes)
                    .run_if(resource_exists::<Casters>),
            );
        render::register(app);
    }
}

#[derive(Resource, Default)]
struct Frame {
    vertices: Arc<Vec<[f32; 4]>>,
    color: [f32; 4],
}

#[derive(Resource, Default)]
struct Cache {
    meshes: BTreeMap<(usize, usize), geometry::Geometry>,
    padding: BTreeMap<(Entity, usize, usize), (Vec3, f32, f32)>,
    ground: Option<terrain::Ground>,
    volumes: BTreeMap<(Entity, usize, usize, usize), Volume>,
    generation: Option<u32>,
}

// W3DShadowGeometry::initFromMesh/initFromHLOD rejects larger source arrays.
const MAX_SHADOW_VOLUME_VERTICES: usize = 16_384;

struct Volume {
    rows: [Vec3; 3],
    position: Vec3,
    light: Vec3,
    triangles: Vec<Vec3>,
}
impl Volume {
    fn rebuild(&self, rows: [Vec3; 3], position: Vec3, light: Vec3) -> bool {
        // ASSUME_NEAR_LIGHTSOURCE is disabled. The old Generals branch tests
        // unnormalized matrix rows and ignores horizontal translations.
        let radians = 0.2_f64 * std::f64::consts::PI;
        let threshold = (radians / 180.0).cos().to_f32().expect("native cosine");
        if self
            .rows
            .into_iter()
            .zip(rows)
            .any(|(old, new)| old.dot(new).abs() < threshold)
        {
            return true;
        }
        if light == self.light {
            (position.z - self.position.z).abs() > 0.1
        } else {
            (position - light)
                .normalize_or_zero()
                .dot((position - self.light).normalize_or_zero())
                .abs()
                < threshold
        }
    }
}

fn source(point: Vec3) -> Vec3 {
    Vec3::new(point.x, -point.z, point.y) * RENDER_TO_SOURCE
}
fn render_point(point: Vec3) -> Vec3 {
    Vec3::new(point.x, point.z, -point.y) * SOURCE_TO_RENDER
}

fn admitted(mesh: &generals_assets::w3d::Mesh, hlod: bool) -> bool {
    use generals_assets::w3d::{GEOMETRY_TYPE_MASK, GEOMETRY_TYPE_SKIN, MESH_FLAG_HIDDEN};
    // HLOD cache uses last-LOD topology even if it is hidden there; visibility
    // belongs to the first-LOD live leaf in updateVolumes.
    if !hlod && mesh.attributes & MESH_FLAG_HIDDEN != 0
        || hlod && mesh.attributes & GEOMETRY_TYPE_MASK == GEOMETRY_TYPE_SKIN
    {
        return false;
    }
    // MeshClass::Load_W3D sets alpha/translucent from pass zero only.
    let transparent = mesh.materials.as_ref().is_some_and(|materials| {
        materials.passes.first().is_some_and(|pass| {
            pass.shader_ids.iter().any(|&id| {
                let shader = materials.shaders[usize::try_from(id).expect("shader id")];
                shader[12] != 0 || shader[3] != 0 || shader[7] != 1
            })
        })
    });
    !transparent || mesh.attributes & 0x8000 != 0 // W3D_MESH_FLAG_CAST_SHADOW
}

type Leaf<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static AnimatedPart>,
        Option<&'static crate::models::model_shadows::StaticShadowPart>,
        &'static GlobalTransform,
        &'static Visibility,
        Option<&'static crate::models::model_render::RigidMesh>,
        Option<&'static crate::render::sorted_view::submission::ModelSubmission>,
    ),
>;

#[derive(bevy::ecs::system::SystemParam)]
struct Inputs<'w> {
    casters: Res<'w, Casters>,
    animations: Res<'w, Animations>,
    ground: Res<'w, Terrain>,
    battle: Option<Res<'w, crate::playtest::Match>>,
}
fn update(
    inputs: Inputs,
    camera: Single<(&GlobalTransform, &Projection), With<WorldCamera>>,
    children: Query<&Children>,
    leaves: Leaf,
    mut cache: ResMut<Cache>,
    mut frame: ResMut<Frame>,
) {
    let Inputs {
        casters,
        animations,
        ground,
        battle,
    } = inputs;
    let terrain_changed = ground.is_changed();
    let (casters, animations, ground, battle) = (
        casters.into_inner(),
        animations.into_inner(),
        ground.into_inner(),
        battle.map(Res::into_inner),
    );
    let vertices = Arc::make_mut(&mut frame.vertices);
    vertices.clear();
    if !casters.volume_enabled {
        return;
    }
    let generation = battle.as_ref().map(|battle| battle.generation);
    if cache.generation != generation {
        cache.meshes.clear();
        cache.padding.clear();
        cache.volumes.clear();
        cache.ground = None;
        cache.generation = generation;
    }
    if terrain_changed || cache.ground.is_none() {
        cache.ground = Some(terrain::Ground::new(ground));
        cache.padding.clear();
    }
    let (camera, projection) = camera.into_inner();
    let clip = projection.get_clip_from_view() * camera.to_matrix().inverse();
    let light = Vec3::from_array(casters.light_position);
    let mut alive = BTreeSet::new();
    for caster in casters.entries.iter().filter(|caster| caster.volume) {
        let model = animations.shadow_model(caster.model);
        // initFromHLOD/initFromMesh rejects the entire geometry when any
        // admitted source submesh exceeds MAX_SHADOW_VOLUME_VERTS.
        if model.shadow_meshes().iter().any(|mesh| {
            admitted(mesh, model.hlod) && mesh.shadow_positions().len() > MAX_SHADOW_VOLUME_VERTICES
        }) {
            continue;
        }
        let position = source(caster.transform.translation());
        // Native Update ignores the never-positioned identity render object.
        if position == Vec3::ZERO {
            continue;
        }
        let key = (caster.root, caster.module, caster.model);
        alive.insert(key);
        let (floor, length) = floor(&mut cache, caster, model, ground, casters, position, light);
        let mut light = light;
        if length != 0.0 {
            let xx = light.x * light.x;
            let yy = light.y * light.y;
            let height = (xx + yy).sqrt() * length;
            if height > light.z {
                light.z = height;
            }
        }
        if let Ok(children) = children.get(caster.root) {
            append_volume(
                &mut cache,
                &Draw {
                    caster,
                    model,
                    light,
                    floor,
                    clip,
                },
                &leaves,
                children,
                vertices,
            );
        }
    }
    // Hiding an HLOD child/root does not destroy its native shadow cache.
    // Keep motion thresholds and immobile padding through hidden intervals;
    // retire on root destruction or a visible render-object replacement.
    let current_roots: BTreeSet<_> = alive.iter().map(|&(root, _, _)| root).collect();
    let live_root = |root| children.get(root).is_ok();
    let retained = |root, module, model| {
        live_root(root)
            && (!current_roots.contains(&root) || alive.contains(&(root, module, model)))
    };
    cache
        .padding
        .retain(|&(root, module, model), _| retained(root, module, model));
    cache
        .volumes
        .retain(|&(root, module, model, _), _| retained(root, module, model));
    frame.color = casters.shadow_color;
}

fn bounds(
    bounds: &generals_assets::w3d::Bounds,
    mut transform: impl FnMut(Vec3) -> Vec3,
) -> (Vec3, Vec3) {
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for x in [bounds.min[0], bounds.max[0]] {
        for y in [bounds.min[1], bounds.max[1]] {
            for z in [bounds.min[2], bounds.max[2]] {
                let point = transform(Vec3::new(x, y, z));
                low = low.min(point);
                high = high.max(point);
            }
        }
    }
    (low, high)
}

fn mesh_world(
    world: bevy::math::Affine3A,
    rigid: bool,
    bound: bevy::math::Affine3A,
) -> bevy::math::Affine3A {
    if rigid { world } else { world * bound }
}

fn root_bounds(model: &generals_assets::w3d::Model, world: GlobalTransform) -> (Vec3, Vec3) {
    bounds(&model.scene_bounds, |point| {
        source(world.transform_point(render_point(point)))
    })
}

struct Draw<'a> {
    caster: &'a crate::models::model_shadows::Caster,
    model: &'a generals_assets::w3d::Model,
    light: Vec3,
    floor: f32,
    clip: Mat4,
}
fn append_volume(
    cache: &mut Cache,
    draw: &Draw,
    leaves: &Leaf,
    children: &Children,
    vertices: &mut Vec<[f32; 4]>,
) {
    let Draw {
        caster,
        model,
        light,
        floor,
        clip,
    } = *draw;
    let mut meshes = BTreeSet::new();
    for child in children {
        let Ok((part, static_part, world, visibility, rigid, submission)) = leaves.get(*child)
        else {
            continue;
        };
        if *visibility == Visibility::Hidden {
            continue;
        }
        let mesh_index = if let Some(part) = part {
            if part.model != caster.model || part.module != caster.module {
                continue;
            }
            part.binding.mesh
        } else if let Some(part) = static_part {
            part.0
        } else {
            continue;
        };
        let Some(visible) = model.meshes.get(mesh_index) else {
            continue;
        };
        let ordinal = visible.subobject_order;
        if !meshes.insert(ordinal) {
            continue;
        }
        let Some(mesh) = model
            .shadow_meshes()
            .iter()
            .find(|mesh| mesh.subobject_order == ordinal)
        else {
            continue;
        };
        if !admitted(mesh, model.hlod) {
            continue;
        }
        let local = mesh.shadow_positions();
        let bound = submission.map_or_else(
            || crate::render::sorted_view::submission::bound_transform(visible.bound_transform),
            |submission| submission.bound_transform,
        );
        let world = mesh_world(world.affine(), rigid.is_some(), bound);
        let basis = Mat3::from_cols(
            source(world.transform_vector3(render_point(Vec3::X))),
            source(world.transform_vector3(render_point(Vec3::Y))),
            source(world.transform_vector3(render_point(Vec3::Z))),
        );
        let rows = basis.transpose().to_cols_array_2d().map(Vec3::from_array);
        let position = source(world.translation.into());
        let key = (caster.root, caster.module, caster.model, ordinal);
        if cache
            .volumes
            .get(&key)
            .is_none_or(|volume| volume.rebuild(rows, position, light))
        {
            let geometry = cache
                .meshes
                .entry((caster.model, ordinal))
                .or_insert_with(|| geometry::Geometry::new(local, &mesh.indices));
            let light_local = source(world.inverse().transform_point3(render_point(light)));
            let (low, high) = bounds(&visible.bounds, |point| {
                source(world.transform_point3(render_point(point)))
            });
            let scale = geometry::extrusion(low, high, light, floor);
            let triangles = geometry.volume(light_local, scale);
            cache.volumes.insert(
                key,
                Volume {
                    rows,
                    position,
                    light,
                    triangles,
                },
            );
        }
        for &point in &cache.volumes[&key].triangles {
            vertices
                .push((clip * world.transform_point3(render_point(point)).extend(1.0)).to_array());
        }
    }
}

fn floor(
    cache: &mut Cache,
    caster: &crate::models::model_shadows::Caster,
    model: &generals_assets::w3d::Model,
    ground: &Terrain,
    casters: &Casters,
    position: Vec3,
    light: Vec3,
) -> (f32, f32) {
    let key = (caster.root, caster.module, caster.model);
    let mut length = caster.shadow_length_scale;
    let floor = if (position.z - caster.ground_height).abs() >= 2.0 {
        position.z - ((position.z - casters.minimum_terrain_height).abs() + 0.1)
    } else if caster.immobile {
        if !cache.padding.contains_key(&key) {
            let (low, high) = root_bounds(model, caster.transform);
            let (padding, clamp) = terrain::padding(
                ground,
                cache.ground.as_ref().expect("shadow heightmap"),
                position,
                low,
                high,
                light,
                length,
            );
            cache.padding.insert(key, (position, padding, clamp));
        }
        let (_, padding, clamp) = cache.padding[&key];
        length = clamp;
        position.z - padding
    } else {
        position.z - 0.1
    };
    (floor, length)
}
