//! `W3DTreeBuffer::drawTrees` / `W3DProjectedShadowManager::queueDecal`, SH 2bfaea60.
use super::state::{Buffer, Topple};
use crate::{render::source_material::SourceMaterial, world::terrain::Terrain};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::{ImageAddressMode, ImageSampler},
    mesh::Indices,
    prelude::*,
    render::render_resource::{CompareFunction, PrimitiveTopology},
};
use generals_assets::virtual_assets::VirtualAssets;
use std::error::Error;

// Z, tree scale, heading, sway and push are deliberately absent: the native
// standalone shadow keeps angle zero and projects the authored size onto terrain.
#[derive(PartialEq)]
struct Decal {
    center: [f32; 2],
    size: f32,
}

#[derive(Resource)]
pub struct Shadows {
    pub(super) decals_enabled: bool,
    image: Option<Image>,
    mesh: Option<Handle<Mesh>>,
    mesh_entity: Option<Entity>,
    current: Vec<Decal>,
    next: Vec<Decal>,
}

pub fn load(assets: &VirtualAssets, has_trees: bool) -> Result<Shadows, Box<dyn Error>> {
    Ok(Shadows {
        decals_enabled: true,
        image: if has_trees {
            Some(texture(assets, "shadow.tga")?)
        } else {
            None
        },
        mesh: None,
        mesh_entity: None,
        current: Vec::new(),
        next: Vec::new(),
    })
}

pub fn texture(assets: &VirtualAssets, name: &str) -> Result<Image, Box<dyn Error>> {
    let mut image = crate::source_texture::load(assets, name)?;
    image.texture_descriptor.format = image.texture_descriptor.format.remove_srgb_suffix();
    if let ImageSampler::Descriptor(sampler) = &mut image.sampler {
        sampler.address_mode_u = ImageAddressMode::ClampToEdge;
        sampler.address_mode_v = ImageAddressMode::ClampToEdge;
        // Set_Mip_Mapping(FILTER_TYPE_NONE), retaining original min/mag defaults.
        sampler.lod_min_clamp = 0.0;
        sampler.lod_max_clamp = 0.0;
    }
    Ok(image)
}

impl Shadows {
    // Reuses both selection allocations and keeps the aggregate GPU mesh untouched
    // while only tree sway/push changes. Rebuild only when decal geometry changes.
    fn select(&mut self, buffer: &Buffer) -> bool {
        self.next.clear();
        if !self.decals_enabled {
            let changed = !self.current.is_empty();
            self.current.clear();
            return changed;
        }
        for tree in &buffer.trees {
            let Some(kind) = tree.kind else {
                continue;
            };
            let data = &buffer.types[kind];
            if tree.visible && data.shadow && !matches!(tree.topple, Topple::Falling | Topple::Down)
            {
                self.next.push(Decal {
                    center: [tree.position[0], tree.position[1]],
                    size: data.shadow_size,
                });
            }
        }
        if self.next == self.current {
            return false;
        }
        std::mem::swap(&mut self.next, &mut self.current);
        true
    }

    pub(super) fn draw(
        &mut self,
        buffer: &Buffer,
        terrain: &Terrain,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<SourceMaterial>,
        images: &mut Assets<Image>,
    ) {
        if self.image.is_none() && self.mesh.is_none() {
            return;
        }
        if !self.select(buffer) {
            return;
        }
        if self.current.is_empty() {
            if let Some(entity) = self.mesh_entity {
                commands.entity(entity).remove::<Mesh3d>();
            }
            return;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, Vec::<[f32; 2]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()));
        for decal in &self.current {
            let part = terrain.object_decal(
                Vec2::from_array(decal.center),
                Vec2::splat(decal.size),
                Vec2::ZERO,
                0.0,
                [1.0; 4],
            );
            mesh.merge(&part)
                .expect("matching projected shadow attributes");
        }
        if mesh.count_vertices() == 0 || mesh.indices().is_none_or(Indices::is_empty) {
            if let Some(entity) = self.mesh_entity {
                commands.entity(entity).remove::<Mesh3d>();
            }
            return;
        }
        if let Some(handle) = &self.mesh {
            *meshes.get_mut(handle).expect("tree shadow aggregate mesh") = mesh;
            commands
                .entity(self.mesh_entity.expect("tree shadow aggregate entity"))
                .insert(Mesh3d(handle.clone()));
        } else {
            let handle = meshes.add(mesh);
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
            material.texture =
                Some(images.add(self.image.take().expect("original shadow texture")));
            let entity = commands
                .spawn((
                    Mesh3d(handle.clone()),
                    MeshMaterial3d(materials.add(material)),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    NoFrustumCulling,
                    RenderLayers::layer(12),
                ))
                .id();
            self.mesh_entity = Some(entity);
            self.mesh = Some(handle);
        }
    }
}

#[cfg(all(test, local_validation))]
mod tests {
    use super::*;

    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/tree_buffer/shadows/tests/installed_items.rs"
    ));
}
