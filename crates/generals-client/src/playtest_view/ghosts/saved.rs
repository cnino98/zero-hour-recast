//! `W3DGhostObject::xfer` recreates each frozen model from source art, then applies
//! its parent/subobject matrices and visibility. Never persist Bevy handles.
use super::{Ghost, Memory, NativeWorld};
use crate::{
    effects::physical_debris::FrozenTransform,
    models::model_render::RigidMesh,
    playtest::Match,
    playtest_view::{Geometry, Models, UnitVisual},
    render::sorted_view::{RenderInstance, SourceScale, submission::ModelSubmission},
    render::source_material::SourceMaterial,
    world::light_environment::DrawPose,
};
use bevy::{
    camera::visibility::RenderLayers, math::Affine3A, mesh::VertexAttributeValues, prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum Root {
    Actor(usize),
    World(usize),
}
#[derive(Serialize, Deserialize)]
pub struct Saved(Vec<SavedMemory>);
#[derive(Serialize, Deserialize)]
struct SavedMemory {
    original: Root,
    seen: Vec<bool>,
    ghosts: Vec<(usize, Snapshot)>,
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    transform: [[f32; 4]; 3],
    frozen: Option<[f32; 16]>,
    pose: Option<([f32; 3], [[f32; 3]; 3])>,
    scale: Option<f32>,
    parts: Vec<Part>,
}
#[derive(Serialize, Deserialize)]
struct Part {
    model: usize,
    mesh: usize,
    color: usize,
    transform: [[f32; 4]; 3],
    visible: bool,
    rigid: Option<([f32; 12], [f32; 3])>,
    bound: Option<[f32; 12]>,
    positions: Vec<[f32; 3]>,
    normals: Option<Vec<[f32; 3]>>,
    ambient: [f32; 4],
    diffuse: [f32; 4],
    emissive: [f32; 4],
    opacity: f32,
    uv: [f32; 4],
    detail_uv: [f32; 4],
    height: Option<f32>,
    layers: Vec<usize>,
}

fn root(world: &World, entity: Entity) -> Result<Root, String> {
    world.get::<UnitVisual>(entity).map_or_else(
        || {
            world.get::<NativeWorld>(entity).map_or_else(
                || Err("Saved ghost has no native drawable identity".into()),
                |native| Ok(Root::World(native.index)),
            )
        },
        |visual| Ok(Root::Actor(visual.index)),
    )
}
fn transform(value: &Transform) -> [[f32; 4]; 3] {
    [
        value.translation.extend(0.0).to_array(),
        value.rotation.to_array(),
        value.scale.extend(0.0).to_array(),
    ]
}
fn restore_transform(value: [[f32; 4]; 3]) -> Transform {
    Transform {
        translation: Vec4::from_array(value[0]).truncate(),
        rotation: Quat::from_array(value[1]),
        scale: Vec4::from_array(value[2]).truncate(),
    }
}

pub fn capture(world: &mut World) -> Result<Saved, String> {
    let mut query = world.query::<(Entity, &Memory)>();
    let mut memories = Vec::new();
    for (entity, memory) in query.iter(world) {
        if memory.generation != world.resource::<Match>().generation {
            continue;
        }
        let mut ghosts = Vec::new();
        for (owner, ghost) in memory.players.iter().enumerate() {
            if let Some(ghost) = ghost {
                ghosts.push((owner, capture_snapshot(world, *ghost)?));
            }
        }
        memories.push(SavedMemory {
            original: root(world, entity)?,
            seen: memory.seen.clone(),
            ghosts,
        });
    }
    Ok(Saved(memories))
}
fn capture_snapshot(world: &World, entity: Entity) -> Result<Snapshot, String> {
    let mut parts = Vec::new();
    if let Some(children) = world.get::<Children>(entity) {
        for child in children {
            parts.push(capture_part(world, *child)?);
        }
    }
    Ok(Snapshot {
        transform: transform(
            world
                .get::<Transform>(entity)
                .ok_or("Ghost transform is missing")?,
        ),
        frozen: world
            .get::<FrozenTransform>(entity)
            .map(FrozenTransform::saved_matrix),
        pose: world
            .get::<DrawPose>(entity)
            .map(|pose| (pose.position, pose.basis)),
        scale: world.get::<SourceScale>(entity).map(|scale| scale.0),
        parts,
    })
}
fn capture_part(world: &World, entity: Entity) -> Result<Part, String> {
    let mesh = world.get::<Mesh3d>(entity).ok_or("Ghost mesh is missing")?;
    let material = world
        .get::<MeshMaterial3d<SourceMaterial>>(entity)
        .ok_or("Ghost material is missing")?;
    let materials = world.resource::<Assets<SourceMaterial>>();
    let material = materials
        .get(&material.0)
        .ok_or("Ghost material asset is missing")?;
    let submission = world.get::<ModelSubmission>(entity);
    let geometry = world.resource::<Geometry>();
    let mut identity = None;
    'models: for (model, parts) in geometry.models.iter().enumerate() {
        for (index, source) in parts.iter().enumerate() {
            let matches = match (&source.submission, submission) {
                (Some(source), Some(current)) => {
                    std::sync::Arc::ptr_eq(&source.mesh, &current.mesh)
                        && source.pass == current.pass
                        && source.polygon_order == current.polygon_order
                }
                _ => source.mesh == mesh.0,
            };
            if matches {
                let color = source
                    .materials
                    .iter()
                    .position(|handle| {
                        materials.get(handle).is_some_and(|source| {
                            source.texture == material.texture
                                && source.detail_texture == material.detail_texture
                        })
                    })
                    .ok_or("Ghost source house texture is missing")?;
                identity = Some((model, index, color));
                break 'models;
            }
        }
    }
    let (model, part, color) = identity.ok_or("Ghost source model part is missing")?;
    let mesh = world
        .resource::<Assets<Mesh>>()
        .get(&mesh.0)
        .ok_or("Ghost mesh asset is missing")?;
    let VertexAttributeValues::Float32x3(positions) = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .ok_or("Ghost positions are missing")?
    else {
        return Err("Ghost position format is invalid".into());
    };
    let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(normals)) => Some(normals.clone()),
        None => None,
        _ => return Err("Ghost normal format is invalid".into()),
    };
    let p = &material.parameters;
    Ok(Part {
        model,
        mesh: part,
        color,
        transform: transform(
            world
                .get::<Transform>(entity)
                .ok_or("Ghost leaf transform is missing")?,
        ),
        visible: world
            .get::<Visibility>(entity)
            .is_none_or(|value| *value != Visibility::Hidden),
        rigid: world
            .get::<RigidMesh>(entity)
            .map(|rigid| (rigid.local.to_cols_array(), rigid.model_offset.to_array())),
        bound: submission.map(|submission| submission.bound_transform.to_cols_array()),
        positions: positions.clone(),
        normals,
        ambient: p.ambient.to_array(),
        diffuse: p.diffuse.to_array(),
        emissive: p.emissive.to_array(),
        opacity: p.opacity,
        uv: p.uv_transform.to_array(),
        detail_uv: p.detail_uv_transform.to_array(),
        height: world
            .get::<crate::world::light_environment::Bounds>(entity)
            .map(|bounds| bounds.native_height),
        layers: world
            .get::<RenderLayers>(entity)
            .ok_or("Ghost render layers are missing")?
            .iter()
            .collect(),
    })
}

pub fn validate(saved: &Saved, world: &World) -> Result<(), String> {
    let game = &world.resource::<Match>().simulation;
    let mut roots = BTreeSet::new();
    for memory in &saved.0 {
        let exists = match memory.original {
            Root::Actor(id) => id < game.entities.len(),
            Root::World(id) => world
                .resource::<crate::playtest_view::WorldObjects>()
                .0
                .iter()
                .any(|object| object.native_object == Some(id)),
        };
        if !exists || !roots.insert(&memory.original) || memory.seen.len() != game.players.len() {
            return Err("Invalid saved ghost identity or observation history".into());
        }
        let mut owners = BTreeSet::new();
        for (owner, snapshot) in &memory.ghosts {
            if *owner >= game.players.len()
                || !owners.insert(owner)
                || !snapshot.transform.iter().flatten().all(|v| v.is_finite())
                || snapshot
                    .frozen
                    .is_some_and(|m| !crate::effects::physical_debris::saved::valid_matrix(m))
                || snapshot.scale.is_some_and(|scale| !scale.is_finite())
                || snapshot.pose.as_ref().is_some_and(|(position, basis)| {
                    !position
                        .iter()
                        .chain(basis.iter().flatten())
                        .all(|v| v.is_finite())
                })
            {
                return Err("Invalid saved ghost transform or viewer".into());
            }
            for part in &snapshot.parts {
                let (vertices, materials, order) = source_shape(world, part)?;
                if part.color >= materials
                    || part.positions.len() != vertices
                    || !part.valid()
                    || part
                        .layers
                        .iter()
                        .any(|layer| ![order.layer(1.0), order.layer(part.opacity)].contains(layer))
                {
                    return Err("Invalid saved ghost geometry or source render layer".into());
                }
            }
        }
    }
    Ok(())
}

impl Part {
    fn valid(&self) -> bool {
        self.positions
            .iter()
            .flatten()
            .chain(self.transform.iter().flatten())
            .chain(&self.ambient)
            .chain(&self.diffuse)
            .chain(&self.emissive)
            .chain(&self.uv)
            .chain(&self.detail_uv)
            .all(|value| value.is_finite())
            && self.normals.as_ref().is_none_or(|normals| {
                normals.len() == self.positions.len()
                    && normals.iter().flatten().all(|value| value.is_finite())
            })
            && self.rigid.as_ref().is_none_or(|(matrix, offset)| {
                matrix.iter().chain(offset).all(|value| value.is_finite())
            })
            && self
                .bound
                .is_none_or(|matrix| matrix.iter().all(|value| value.is_finite()))
            && self.height.is_none_or(f32::is_finite)
            && self.opacity.is_finite()
    }
}

fn source_shape(
    world: &World,
    part: &Part,
) -> Result<(usize, usize, crate::models::model_render::RenderOrder), String> {
    if let Some(models) = world.get_resource::<Models>() {
        let source = models
            .parts
            .get(part.model)
            .and_then(|model| model.get(part.mesh))
            .ok_or("Saved ghost art binding is missing")?;
        return Ok((
            source.mesh.count_vertices(),
            models.colors.len() + 1,
            source.order,
        ));
    }
    let geometry = world
        .get_resource::<Geometry>()
        .ok_or("Saved ghost source geometry is missing")?;
    let source = geometry
        .models
        .get(part.model)
        .and_then(|model| model.get(part.mesh))
        .ok_or("Saved ghost prepared binding is missing")?;
    let mesh = world
        .resource::<Assets<Mesh>>()
        .get(&source.mesh)
        .ok_or("Saved ghost prepared mesh is missing")?;
    Ok((mesh.count_vertices(), source.materials.len(), source.order))
}

pub fn restore(saved: Saved, world: &mut World) -> Result<(), String> {
    let mut query = world.query_filtered::<Entity, Or<(With<UnitVisual>, With<NativeWorld>)>>();
    let roots: std::collections::BTreeMap<_, _> = query
        .iter(world)
        .map(|entity| Ok((root(world, entity)?, entity)))
        .collect::<Result<_, String>>()?;
    let generation = world.resource::<Match>().generation;
    let viewer = world.resource::<Match>().viewed_player();
    for memory in saved.0 {
        let original = *roots
            .get(&memory.original)
            .ok_or("Restored ghost parent is missing")?;
        let mut players = vec![None; memory.seen.len()];
        for (owner, snapshot) in memory.ghosts {
            let visible = if owner == viewer {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            let ghost = world
                .spawn((
                    Ghost {
                        original,
                        owner,
                        generation,
                    },
                    restore_transform(snapshot.transform),
                    visible,
                ))
                .id();
            if let Some(matrix) = snapshot.frozen {
                world
                    .entity_mut(ghost)
                    .insert(FrozenTransform::from_saved_matrix(matrix));
            }
            if let Some((position, basis)) = snapshot.pose {
                world.entity_mut(ghost).insert(DrawPose { position, basis });
            }
            if let Some(scale) = snapshot.scale {
                world.entity_mut(ghost).insert(SourceScale(scale));
            }
            let instance = RenderInstance::new();
            for part in snapshot.parts {
                restore_part(part, ghost, &instance, world)?;
            }
            players[owner] = Some(ghost);
        }
        if players.get(viewer).is_some_and(Option::is_some) {
            world.entity_mut(original).insert(Visibility::Hidden);
        }
        world.entity_mut(original).insert(Memory {
            players,
            seen: memory.seen,
            generation,
        });
    }
    Ok(())
}
fn restore_part(
    part: Part,
    parent: Entity,
    instance: &RenderInstance,
    world: &mut World,
) -> Result<(), String> {
    let source = &world.resource::<Geometry>().models[part.model][part.mesh];
    let (mesh, material, order, mut submission, mut bounds) = (
        source.mesh.clone(),
        source.materials[part.color].clone(),
        source.order,
        source.submission.clone(),
        source.light_bounds,
    );
    let mut mesh = world
        .resource::<Assets<Mesh>>()
        .get(&mesh)
        .ok_or("Restored source mesh is missing")?
        .clone();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, part.positions);
    if let Some(normals) = part.normals {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    }
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let mut material = world
        .resource::<Assets<SourceMaterial>>()
        .get(&material)
        .ok_or("Restored source material is missing")?
        .clone();
    material.mapper = None;
    material.parameters.ambient = Vec4::from_array(part.ambient);
    material.parameters.diffuse = Vec4::from_array(part.diffuse);
    material.parameters.emissive = Vec4::from_array(part.emissive);
    material.parameters.opacity = part.opacity;
    material.parameters.uv_transform = Vec4::from_array(part.uv);
    material.parameters.detail_uv_transform = Vec4::from_array(part.detail_uv);
    let material = world.resource_mut::<Assets<SourceMaterial>>().add(material);
    let mut child = world.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        restore_transform(part.transform),
        if part.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
        order,
        RenderLayers::from_layers(&part.layers),
        instance.clone(),
        ChildOf(parent),
    ));
    if let Some((matrix, offset)) = part.rigid {
        child.insert(RigidMesh {
            local: Affine3A::from_cols_array(&matrix),
            model_offset: Vec3::from_array(offset),
        });
        if let Some(submission) = &submission {
            child.insert(submission.mesh.bounds);
        }
    }
    if let Some(submission) = &mut submission {
        if let Some(bound) = part.bound {
            submission.bound_transform = Affine3A::from_cols_array(&bound);
        }
        child.insert(submission.clone());
    }
    if let Some(bounds) = &mut bounds {
        if let Some(height) = part.height {
            bounds.native_height = height;
        }
        child.insert(*bounds);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
