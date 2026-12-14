//! Preserve Bevy's image readiness and fallback rules, with a writable uniform.
use super::{SourceMaterial, buffers::Buffers};
use crate::render::source_material::{MaterialKey, Parameters};
use bevy::{
    ecs::system::{SystemParamItem, lifetimeless::SResMut},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupLayout, BindGroupLayoutEntry, BindingType,
            BufferBindingType, BufferInitDescriptor, BufferUsages, OwnedBindingResource, Sampler,
            ShaderStages, ShaderType, UnpreparedBindGroup, encase,
        },
        renderer::RenderDevice,
    },
};

#[derive(AsBindGroup)]
pub struct Textures {
    #[texture(1)]
    #[sampler(2)]
    texture: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    shroud: Option<Handle<Image>>,
    #[texture(5)]
    #[sampler(6)]
    detail_texture: Option<Handle<Image>>,
    #[texture(7)]
    #[sampler(8)]
    clouds: Option<Handle<Image>>,
    #[texture(9)]
    #[sampler(10)]
    macro_texture: Option<Handle<Image>>,
}

impl From<&SourceMaterial> for Textures {
    fn from(material: &SourceMaterial) -> Self {
        Self {
            texture: material.texture.clone(),
            shroud: material.shroud.clone(),
            detail_texture: material.detail_texture.clone(),
            clouds: material.noise[0].clone(),
            macro_texture: material.noise[1].clone(),
        }
    }
}

#[derive(Resource, Default)]
pub struct Samplers(Vec<(bevy::image::ImageSamplerDescriptor, Sampler)>);

pub(super) type TextureParams = (<Textures as AsBindGroup>::Param, SResMut<Samplers>);

pub(super) fn texture_bindings(
    material: &SourceMaterial,
    layout: &BindGroupLayout,
    device: &RenderDevice,
    (textures, samplers): &mut SystemParamItem<TextureParams>,
    force_no_bindless: bool,
) -> Result<UnpreparedBindGroup, AsBindGroupError> {
    let mut group = Textures::from(material).unprepared_bind_group(
        layout,
        device,
        textures,
        force_no_bindless,
    )?;
    for (binding, descriptor) in [2, 6, 8, 10].into_iter().zip(&material.sampler_overrides) {
        if let Some(descriptor) = descriptor
            && let Some((_, OwnedBindingResource::Sampler(_, sampler))) = group
                .bindings
                .iter_mut()
                .find(|(index, _)| *index == binding)
        {
            let cached = samplers
                .0
                .iter()
                .find(|(existing, _)| existing == descriptor)
                .map(|(_, sampler)| sampler.clone());
            *sampler = cached.unwrap_or_else(|| {
                let sampler = device.create_sampler(&descriptor.as_wgpu());
                samplers.0.push((descriptor.clone(), sampler.clone()));
                sampler
            });
        }
    }
    Ok(group)
}

impl AsBindGroup for SourceMaterial {
    type Data = MaterialKey;
    type Param = (TextureParams, SResMut<Buffers>);

    fn label() -> &'static str {
        "SourceMaterial"
    }

    fn bind_group_data(&self) -> Self::Data {
        self.into()
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        (textures, buffers): &mut SystemParamItem<Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        let mut group = texture_bindings(self, layout, device, textures, force_no_bindless)?;
        let mut bytes = encase::UniformBuffer::new(Vec::new());
        bytes
            .write(&self.parameters)
            .expect("SourceMaterial uniform layout");
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("SourceMaterial uniform"),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            contents: bytes.as_ref(),
        });
        if let Some(id) = self.render_asset_id {
            buffers.insert(id, self, &group.bindings, buffer.clone());
        }
        group
            .bindings
            .push((0, OwnedBindingResource::Buffer(buffer)));
        Ok(group)
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let mut entries = Textures::bind_group_layout_entries(device, force_no_bindless);
        // Match the derived uniform layout exactly, including compute visibility.
        entries.push(BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX | ShaderStages::FRAGMENT | ShaderStages::COMPUTE,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: Some(Parameters::min_size()),
            },
            count: None,
        });
        entries
    }
}
