//! Give mapped UI regions independent sampling bounds with exact source pixels.
use super::Picture;
use bevy::{
    image::{
        ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor,
        TextureFormatPixelInfo,
    },
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension},
};
use generals_assets::virtual_assets::VirtualAssets;
use std::{collections::BTreeMap, error::Error};

pub(super) fn key(name: &str) -> String {
    format!("mapped-image/{name}")
}

pub(super) fn cache(
    assets: &VirtualAssets,
    textures: &mut BTreeMap<String, Image>,
    pictures: &BTreeMap<String, Picture>,
) -> Result<(), Box<dyn Error>> {
    let mut decoded = BTreeMap::new();
    // All ImageNode regions on a loaded atlas need their own sampling boundary.
    // Rotated source icons retain their separate UV-material rendering path.
    for (name, picture) in pictures {
        if picture.status != "NONE" {
            continue;
        }
        let Some(source) = textures.get(&picture.texture) else {
            continue;
        };
        if source.texture_descriptor.format.is_compressed()
            && !decoded.contains_key(&picture.texture)
        {
            decoded.insert(
                picture.texture.clone(),
                crate::source_texture::ui_pixels(assets, &picture.texture, source).map_err(
                    |error| format!("mapped image {name}, atlas {}: {error}", picture.texture),
                )?,
            );
        }
        let source = decoded.get(&picture.texture).unwrap_or(source);
        let image = crop(source, picture.atlas_rect(source.size_f32()))
            .map_err(|error| format!("mapped image {name}, atlas {}: {error}", picture.texture))?;
        textures.insert(key(name), image);
    }
    Ok(())
}

fn crop(source: &Image, region: Rect) -> Result<Image, Box<dyn Error>> {
    let min = region.min.floor().as_uvec2();
    let max = region.max.ceil().as_uvec2();
    if !region.min.is_finite()
        || !region.max.is_finite()
        || !region.min.cmpge(Vec2::ZERO).all()
        || !region.max.cmpgt(region.min).all()
        || !max.cmpgt(min).all()
        || !max.cmple(source.size()).all()
    {
        return Err("invalid UI mapped-image bounds".into());
    }
    let pixel = source.texture_descriptor.format.pixel_size()?;
    let stride = usize::try_from(source.width())? * pixel;
    let begin = usize::try_from(min.x)? * pixel;
    let width = usize::try_from(max.x - min.x)? * pixel;
    let original = source.data.as_ref().ok_or("UI atlas lacks CPU pixels")?;
    let mut pixels = Vec::with_capacity(width * usize::try_from(max.y - min.y)?);
    for y in min.y..max.y {
        let offset = usize::try_from(y)? * stride + begin;
        pixels.extend_from_slice(
            original
                .get(offset..offset + width)
                .ok_or("truncated UI atlas")?,
        );
    }
    // W3DDisplay::drawImage requests MIP_LEVELS_1. Keep the authored region's
    // full 0..1 UV slope and clamp at its own edges rather than atlas padding.
    let mut image = Image::new(
        Extent3d {
            width: max.x - min.x,
            height: max.y - min.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        source.texture_descriptor.format,
        source.asset_usage,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    Ok(image)
}

#[cfg(test)]
mod tests;
