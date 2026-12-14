//! Reuse only committed bindings whose nonuniform state is unchanged.
//! Bevy 0.19.1 material.rs recreates these in `prepare_asset`; keeping the extracted
//! event markers still cancels any older `RetryNextUpdate` payload before drawing.
use super::{
    SourceMaterial,
    bindings::{Samplers, TextureParams, texture_bindings},
};
use crate::render::source_material::{MapperBinding, MaterialKey, Parameters};
use bevy::{
    app::SubApp,
    ecs::system::{StaticSystemParam, SystemParam},
    pbr::{
        MaterialBindGroupAllocators, MaterialBindingId, PreparedMaterial, RenderMaterialBindings,
        prepare_material_bind_groups,
    },
    prelude::*,
    render::{
        Render, RenderSystems,
        erased_render_asset::{ErasedRenderAssets, ExtractedAssets, prepare_erased_assets},
        render_asset::prepare_assets,
        render_resource::{
            AsBindGroup, BindGroupId, BindingResources, Buffer, BufferDescriptor, BufferUsages,
            CommandEncoderDescriptor, OwnedBindingResource, PipelineCache, SamplerId, ShaderType,
            TextureViewId, encase,
        },
        renderer::{RenderDevice, RenderQueue},
        texture::GpuImage,
    },
};
use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
    mem::Discriminant,
};

#[derive(PartialEq)]
struct State {
    images: [Option<AssetId<Image>>; 5],
    textures: [(TextureViewId, SamplerId); 5],
    pipeline: MaterialKey,
    alpha: (Discriminant<AlphaMode>, Option<u32>),
    depth_bias: u32,
    mapper: Option<MapperBinding>,
}

impl State {
    fn new(material: &SourceMaterial, resources: &BindingResources) -> Self {
        Self {
            images: [
                &material.texture,
                &material.shroud,
                &material.detail_texture,
                &material.noise[0],
                &material.noise[1],
            ]
            .map(|image| image.as_ref().map(Handle::id)),
            textures: std::array::from_fn(|index| {
                let texture_binding =
                    u32::try_from(index * 2 + 1).expect("material texture binding");
                let texture = resources
                    .iter()
                    .find(|(binding, _)| *binding == texture_binding);
                let sampler = resources
                    .iter()
                    .find(|(binding, _)| *binding == texture_binding + 1);
                let Some((_, OwnedBindingResource::TextureView(_, texture))) = texture else {
                    unreachable!("derived SourceMaterial texture binding");
                };
                let Some((_, OwnedBindingResource::Sampler(_, sampler))) = sampler else {
                    unreachable!("derived SourceMaterial sampler binding");
                };
                (texture.id(), sampler.id())
            }),
            pipeline: material.into(),
            alpha: (
                std::mem::discriminant(&material.alpha_mode),
                match material.alpha_mode {
                    AlphaMode::Mask(cutoff) => Some(cutoff.to_bits()),
                    _ => None,
                },
            ),
            depth_bias: material.depth_bias.to_bits(),
            mapper: material.mapper,
        }
    }
}

struct Committed {
    binding: MaterialBindingId,
    group: BindGroupId,
}

struct Entry {
    buffer: Buffer,
    state: State,
    committed: Option<Committed>,
}

#[derive(Resource, Default)]
pub struct Buffers {
    entries: BTreeMap<AssetId<SourceMaterial>, Entry>,
    pending: BTreeSet<AssetId<SourceMaterial>>,
    bytes: Vec<u8>,
    copies: Vec<(Buffer, u64)>,
}

impl Buffers {
    pub(super) fn insert(
        &mut self,
        id: AssetId<SourceMaterial>,
        material: &SourceMaterial,
        resources: &BindingResources,
        buffer: Buffer,
    ) {
        self.entries.insert(
            id,
            Entry {
                buffer,
                state: State::new(material, resources),
                committed: None,
            },
        );
        self.pending.insert(id);
    }

    fn stage(&mut self, buffer: Buffer, parameters: &Parameters) {
        let start = self.bytes.len();
        let size = usize::try_from(Parameters::min_size().get()).expect("uniform size");
        self.bytes.resize(start + size, 0);
        encase::UniformBuffer::new(&mut self.bytes[start..])
            .write(parameters)
            .expect("SourceMaterial uniform layout");
        self.copies.push((
            buffer,
            u64::try_from(start).expect("uniform staging offset"),
        ));
    }

    fn submit(&self, device: &RenderDevice, queue: &RenderQueue) {
        if self.copies.is_empty() {
            return;
        }
        let staging = device.create_buffer(&BufferDescriptor {
            label: Some("SourceMaterial uniform staging"),
            size: u64::try_from(self.bytes.len()).expect("uniform staging size"),
            usage: BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        staging
            .slice(..)
            .get_mapped_range_mut()
            .copy_from_slice(&self.bytes);
        staging.unmap();
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor {
            label: Some("SourceMaterial uniform copies"),
        });
        for (buffer, offset) in &self.copies {
            encoder.copy_buffer_to_buffer(
                &staging,
                *offset,
                buffer,
                0,
                Parameters::min_size().get(),
            );
        }
        queue.submit([encoder.finish()]);
    }
}

#[derive(SystemParam)]
struct Prepared<'w> {
    materials: Res<'w, ErasedRenderAssets<PreparedMaterial>>,
    bindings: Res<'w, RenderMaterialBindings>,
    allocators: Res<'w, MaterialBindGroupAllocators>,
}

fn committed(
    id: AssetId<SourceMaterial>,
    materials: &ErasedRenderAssets<PreparedMaterial>,
    bindings: &RenderMaterialBindings,
    allocators: &MaterialBindGroupAllocators,
) -> Option<Committed> {
    let binding = *bindings.get(&id.untyped())?;
    let material = materials.get(id)?;
    if material.binding.group != binding.group || material.binding.slot != binding.slot {
        return None;
    }
    let group = allocators
        .get(&TypeId::of::<SourceMaterial>())?
        .get(binding.group)?
        .bind_group()?
        .id();
    Some(Committed { binding, group })
}

pub(super) fn register(render: &mut SubApp) {
    render
        .init_resource::<Samplers>()
        .init_resource::<Buffers>()
        .add_systems(
            Render,
            (
                update_uniforms
                    .in_set(RenderSystems::PrepareAssets)
                    .after(prepare_assets::<GpuImage>)
                    .before(prepare_erased_assets::<MeshMaterial3d<SourceMaterial>>),
                commit
                    .in_set(RenderSystems::PrepareBindGroups)
                    .after(prepare_material_bind_groups),
            ),
        );
}

fn update_uniforms(
    mut extracted: ResMut<ExtractedAssets<MeshMaterial3d<SourceMaterial>>>,
    mut buffers: ResMut<Buffers>,
    prepared: Prepared,
    mut textures: StaticSystemParam<TextureParams>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    pipelines: Res<PipelineCache>,
) {
    let Prepared {
        materials,
        bindings,
        allocators,
    } = prepared;
    let (materials, bindings, allocators) = (
        materials.into_inner(),
        bindings.into_inner(),
        allocators.into_inner(),
    );
    let (device, queue, pipelines) = (
        device.into_inner(),
        queue.into_inner(),
        pipelines.into_inner(),
    );
    buffers.bytes.clear();
    buffers.copies.clear();
    for id in &extracted.removed {
        buffers.entries.remove(id);
        buffers.pending.remove(id);
    }
    if extracted.extracted.is_empty() {
        return;
    }
    let layout =
        pipelines.get_bind_group_layout(&SourceMaterial::bind_group_layout_descriptor(device));
    extracted.extracted.retain(|(id, material)| {
        let Some(entry) = buffers.entries.get(id) else {
            return true;
        };
        let (Some(previous), Some(current)) = (
            &entry.committed,
            committed(*id, materials, bindings, allocators),
        ) else {
            return true;
        };
        if previous.binding.group != current.binding.group
            || previous.binding.slot != current.binding.slot
            || previous.group != current.group
        {
            return true;
        }
        let Ok(group) = texture_bindings(material, &layout, device, &mut textures, false) else {
            return true;
        };
        if State::new(material, &group.bindings) != entry.state {
            return true;
        }
        let buffer = entry.buffer.clone();
        buffers.stage(buffer, &material.parameters);
        false
    });
    buffers.submit(device, queue);
}

fn commit(mut buffers: ResMut<Buffers>, prepared: Prepared) {
    let Prepared {
        materials,
        bindings,
        allocators,
    } = prepared;
    let (materials, bindings, allocators) = (
        materials.into_inner(),
        bindings.into_inner(),
        allocators.into_inner(),
    );
    let Buffers {
        entries, pending, ..
    } = &mut *buffers;
    pending.retain(|id| {
        let Some(entry) = entries.get_mut(id) else {
            return false;
        };
        entry.committed = committed(*id, materials, bindings, allocators);
        entry.committed.is_none()
    });
}

#[cfg(all(test, local_validation))]
mod gpu {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_material/upload/gpu.rs"
    ));
}
