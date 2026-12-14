//! `W3DProjectedShadowManager::addShadow` and `queueDecal` for model-attached decals.
use super::{Animations, Caster, Casters, Match, Terrain};
use crate::{
    content::world_data::{RENDER_TO_SOURCE, SOURCE_TO_RENDER},
    playtest_view::WorldCamera,
    render::source_material::SourceMaterial,
    world::terrain::decal::Projection,
};
use bevy::{
    camera::{
        primitives::{Frustum, MeshAabb, Sphere},
        visibility::RenderLayers,
    },
    ecs::system::SystemParam,
    prelude::*,
    render::render_resource::CompareFunction,
};
use generals_assets::w3d::Model;
use std::collections::BTreeMap;
pub const LAYER: usize = 14;

#[derive(PartialEq)]
struct Placement {
    center: Vec2,
    projection: Projection,
    texture: usize,
}
struct Live {
    entity: Entity,
    mesh: Handle<Mesh>,
    placement: Placement,
}

#[derive(Default)]
pub(super) struct Decals {
    entries: BTreeMap<(Entity, usize), Live>,
    terrain: Option<(u32, u64)>,
}

#[derive(SystemParam)]
pub(super) struct Art<'w> {
    terrain: Res<'w, Terrain>,
    animations: Res<'w, Animations>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<SourceMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

impl Placement {
    fn mesh(&self, terrain: &Terrain) -> Mesh {
        terrain.project_decal(self.center, self.projection, [1.0; 4])
    }
}

fn axes(transform: &GlobalTransform) -> Vec2 {
    // queueDecal reads the complete render-object matrix columns, including
    // accumulated nonorthogonal physical bases; no quaternion decomposition.
    let x = transform.affine().matrix3.x_axis;
    let u = Vec2::new(x.x, -x.z);
    if u.length() != 0.0 {
        return u.normalize();
    }
    // queueDecal uses the model Y axis if its X axis points vertically.
    let y = -transform.affine().matrix3.z_axis;
    let v = Vec2::new(y.x, -y.z).try_normalize().unwrap_or(Vec2::NEG_Y);
    Vec2::new(-v.y, v.x)
}

fn placement(caster: &Caster, model: &Model, frustum: &Frustum) -> Option<Placement> {
    let (texture, authored, offset) = caster.decal?;
    let transform = &caster.transform;
    if let Some(sphere) = &model.scene_sphere {
        let [x, y, z] = sphere.center;
        let sphere = Sphere {
            center: transform
                .transform_point(Vec3::new(x, z, -y) * SOURCE_TO_RENDER)
                .into(),
            radius: sphere.radius
                * transform.compute_transform().scale.abs().max_element()
                * SOURCE_TO_RENDER,
        };
        if !frustum.intersects_sphere(&sphere, true) {
            return None;
        }
    }
    Some(Placement {
        texture,
        center: Vec2::new(transform.translation().x, -transform.translation().z) * RENDER_TO_SOURCE,
        projection: projection(
            authored,
            offset,
            &model.scene_bounds,
            axes(transform),
            caster.layer_height,
        )?,
    })
}

fn projection(
    authored: Vec2,
    offset: Vec2,
    bounds: &generals_assets::w3d::Bounds,
    u: Vec2,
    layer_height: f32,
) -> Option<Projection> {
    let dimensions = Vec2::new(
        if authored.x == 0.0 {
            bounds.max[0] - bounds.min[0]
        } else {
            authored.x
        },
        if authored.y == 0.0 {
            bounds.max[1] - bounds.min[1]
        } else {
            authored.y
        },
    );
    if dimensions.x == 0.0 || dimensions.y == 0.0 {
        return None;
    }
    let reciprocal = Vec2::new(1.0 / dimensions.x, -1.0 / dimensions.y);
    Some(Projection {
        u,
        size: Vec2::ONE / reciprocal,
        reciprocal,
        shift: -offset * reciprocal,
        layer_height,
    })
}

pub(super) fn update(
    mut commands: Commands,
    mut casters: ResMut<Casters>,
    battle: Res<Match>,
    camera: Query<&Frustum, With<WorldCamera>>,
    art: Art,
    mut decals: Local<Decals>,
) {
    let Ok(frustum) = camera.single() else {
        return;
    };
    let Art {
        terrain,
        animations,
        mut meshes,
        mut materials,
        mut images,
    } = art;
    let battle = battle.into_inner();
    if !casters.images.is_empty() {
        let sources = std::mem::take(&mut casters.images);
        casters.materials = sources
            .into_iter()
            .map(|image| {
                let mut material = SourceMaterial::new(
                    [0.0; 3],
                    [0.0; 3],
                    [0.0; 3],
                    1.0,
                    AlphaMode::Multiply,
                    false,
                );
                material.parameters.vertex_diffuse = 3;
                material.depth_compare = Some(CompareFunction::GreaterEqual);
                material.texture = Some(images.add(image));
                materials.add(material)
            })
            .collect();
    }
    let revision = (
        battle.generation,
        battle.simulation.terrain_height_revision(),
    );
    let changed = decals.terrain != Some(revision);
    decals.terrain = Some(revision);
    let mut old = std::mem::take(&mut decals.entries);
    for caster in casters
        .entries
        .iter()
        .filter(|caster| caster.decal.is_some())
    {
        let key = (caster.root, caster.module);
        let Some(placement) = placement(caster, animations.shadow_model(caster.model), frustum)
        else {
            continue;
        };
        let material = MeshMaterial3d(casters.materials[placement.texture].clone());
        let live = if let Some(mut live) = old.remove(&key) {
            if changed || live.placement != placement {
                let mesh = placement.mesh(&terrain);
                if let Some(bounds) = mesh.compute_aabb() {
                    commands.entity(live.entity).insert((bounds, material));
                }
                if let Some(mut current) = meshes.get_mut(&live.mesh) {
                    *current = mesh;
                }
                live.placement = placement;
            }
            live
        } else {
            let mesh = meshes.add(placement.mesh(&terrain));
            let entity = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    material,
                    Transform::IDENTITY,
                    Visibility::Visible,
                    RenderLayers::layer(LAYER),
                ))
                .id();
            Live {
                entity,
                mesh,
                placement,
            }
        };
        decals.entries.insert(key, live);
    }
    for live in old.into_values() {
        commands.entity(live.entity).try_despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_axes_use_native_columns_and_vertical_x_fallback() {
        let transform = GlobalTransform::from(Mat4::from_cols(
            Vec4::new(3., 0., -4., 0.),
            Vec4::new(1., 2., 0., 0.),
            Vec4::new(4., 0., -3., 0.),
            Vec4::W,
        ));
        assert_eq!(axes(&transform), Vec2::new(0.6, 0.8));
        let mut matrix = transform.to_matrix();
        matrix.x_axis = Vec4::Y;
        assert_eq!(axes(&GlobalTransform::from(matrix)), Vec2::new(0.6, -0.8));
    }

    #[test]
    fn attached_decal_uses_signed_uv_scale_independent_bbox_axes_and_authored_offset() {
        let bounds = generals_assets::w3d::Bounds {
            min: [-2.0, -6.0, 0.0],
            max: [14.0, 2.0, 1.0],
        };
        let decal = projection(
            Vec2::new(0.0, 4.0),
            Vec2::new(2.0, 1.0),
            &bounds,
            Vec2::X,
            9.5,
        )
        .unwrap();
        assert_eq!(
            decal.reciprocal.to_array().map(f32::to_bits),
            [0.0625_f32, -0.25].map(f32::to_bits)
        );
        assert_eq!(
            decal.shift.to_array().map(f32::to_bits),
            [-0.125_f32, 0.25].map(f32::to_bits)
        );
        assert_eq!(decal.size, Vec2::new(16.0, -4.0));
        assert_eq!(decal.layer_height.to_bits(), 9.5_f32.to_bits());
    }
}
