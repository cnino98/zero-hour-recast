//! `TextureClass::Load_W3D` attributes and `W3DGameClient::setTextureLOD`.
use crate::{render::source_material::SourceMaterial, settings::graphics_settings::GameLod};
use bevy::{prelude::*, render::render_resource::TextureFormat};
use std::collections::HashSet;

pub const ATTRIBUTES: u16 = 0x04 | 0x18 | 0xc0;
// Renderer texture-cache tag, separate from the admitted W3D attribute bits.
pub const ROAD: u16 = 0x8000;
const MIN_MODEL_DIMENSION: u32 = 32;

/// Generate TGA levels. DDS files retain the supplied chain.
pub(super) fn generate(image: &mut Image) {
    if image.texture_descriptor.mip_level_count != 1
        || image.texture_descriptor.format.remove_srgb_suffix() != TextureFormat::Rgba8Unorm
    {
        return;
    }
    let (mut width, mut height) = (image.width() as usize, image.height() as usize);
    let bytes = image.data.as_mut().expect("decoded texture pixels");
    let mut start = 0;
    while width > 1 && height > 1 {
        let next = bytes.len();
        for y in 0..height / 2 {
            for x in 0..width / 2 {
                let base = start + (2 * y * width + 2 * x) * 4;
                for channel in 0..4 {
                    let samples = [0, 4, width * 4, width * 4 + 4]
                        .map(|offset| u16::from(bytes[base + offset + channel]));
                    // BitmapHandlerClass::Combine_A8R8G8B8 shifts each byte separately.
                    let value: u16 = samples.map(|byte| byte >> 2).iter().sum();
                    bytes.push(u8::try_from(value).expect("filtered RGBA8"));
                }
            }
        }
        start = next;
        width /= 2;
        height /= 2;
        image.texture_descriptor.mip_level_count += 1;
    }
}

/// `HeightMap::initData` -> `getTerrainTexture` -> `TerrainTextureClass(height)`:
/// `A1R5G5B5`, `MIP_LEVELS_3`. Whole-class four-pixel atlas borders wrap the same
/// pixels as Repeat on each class, and are aligned through both smaller levels.
pub(super) fn terrain_surface(image: &mut Image) {
    assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
    assert_eq!(image.texture_descriptor.mip_level_count, 1);
    let (mut width, mut height) = (image.width() as usize, image.height() as usize);
    let mut pixels: Vec<[u8; 3]> = image
        .data
        .take()
        .expect("decoded terrain pixels")
        .chunks_exact(4)
        .map(|pixel| [pixel[0] >> 3, pixel[1] >> 3, pixel[2] >> 3])
        .collect();
    let mut bytes = Vec::new();
    let mut levels = 0;
    loop {
        for pixel in &pixels {
            // WebGPU has no A1R5G5B5. RGB10 preserves its normalized samples
            // exactly: (q5 * 33) / 1023 == q5 / 31, before filtering. Alpha is
            // always one, as TerrainTex.cpp explicitly ORs 0x8000.
            let rgb = pixel.map(|channel| u32::from(channel) * 33);
            let packed = rgb[0] | rgb[1] << 10 | rgb[2] << 20 | 3 << 30;
            bytes.extend_from_slice(&packed.to_le_bytes());
        }
        levels += 1;
        if levels == 3 || width == 1 || height == 1 {
            break;
        }
        let mut reduced = Vec::with_capacity(pixels.len() / 4);
        for y in 0..height / 2 {
            for x in 0..width / 2 {
                let base = 2 * y * width + 2 * x;
                reduced.push(std::array::from_fn(|channel| {
                    let sum: u16 = [0, 1, width, width + 1]
                        .iter()
                        .map(|offset| u16::from(pixels[base + offset][channel]))
                        .sum();
                    // D3DX_FILTER_BOX averages each 2x2 footprint. The original
                    // A1R5G5B5 loader rounds the integer channel sum with +2
                    // before shifting by two, then stores five bits again.
                    u8::try_from((sum + 2) / 4).expect("five-bit box sample")
                }));
            }
        }
        pixels = reduced;
        width /= 2;
        height /= 2;
    }
    image.texture_descriptor.format = TextureFormat::Rgb10a2Unorm;
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(bytes);
}

#[derive(Default, Resource)]
pub struct Textures {
    images: Vec<(AssetId<Image>, u16, bool)>,
    applied: Option<u8>,
}

impl Textures {
    pub(crate) fn add(
        &mut self,
        images: &mut Assets<Image>,
        key: &(String, u16),
        image: Image,
    ) -> Handle<Image> {
        self.applied = None;
        let handle = images.add(image);
        self.images
            .push((handle.id(), key.1, key.0.starts_with("art/terrain/")));
        handle
    }
}

pub fn select(image: &mut Image, flags: u16, terrain: bool, reduction: u8) -> bool {
    let available = image.texture_descriptor.mip_level_count;
    let limit = match (flags & 0x04 != 0, (flags & 0xc0) >> 6) {
        (true, _) => 1,
        (false, 0) => available,
        (false, n) => (u32::from(n) + 1).min(available),
    };
    // RoadType requests MIP_LEVELS_3. Apply_Mip_Reduction first limits the
    // original chain, then subtracts reduction; a reduced road cannot expose
    // a fourth source level merely because the DDS file contains one.
    let limit = if flags & ROAD != 0 {
        limit.min(3)
    } else {
        limit
    };
    let mut base = 0;
    while base < u32::from(reduction)
        && base + 1 < limit
        && (terrain || (image.width().min(image.height()) >> base) > MIN_MODEL_DIMENSION)
    {
        base += 1;
    }
    // TextureLoadTaskClass::Apply_Mip_Reduction caps model mips at the 4-pixel
    // surface. Height-map and tree atlases manage their own mip chains.
    let count = if terrain {
        limit - base
    } else {
        let short_side = (image.width().min(image.height()) >> base).max(4);
        let max_levels = short_side.next_power_of_two().ilog2() - 1;
        (limit - base).min(max_levels)
    };
    let old = image.texture_view_descriptor.as_ref();
    if old.map_or(0, |view| view.base_mip_level) == base
        && old
            .and_then(|view| view.mip_level_count)
            .unwrap_or(available - base)
            == count
    {
        return false;
    }
    let view = image
        .texture_view_descriptor
        .get_or_insert_with(Default::default);
    view.base_mip_level = base;
    view.mip_level_count = Some(count);
    true
}

pub fn update(
    lod: Res<GameLod>,
    mut textures: ResMut<Textures>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SourceMaterial>>,
) {
    let lod = lod.into_inner();
    if textures.applied == Some(lod.texture_reduction) {
        return;
    }
    let mut changed = HashSet::new();
    for &(id, flags, terrain) in &textures.images {
        if let Some(mut image) = images.get_mut(id)
            && select(
                image.bypass_change_detection(),
                flags,
                terrain,
                lod.texture_reduction,
            )
        {
            image.into_inner();
            changed.insert(id);
        }
    }
    if !changed.is_empty() {
        let affected: Vec<_> = materials
            .iter()
            .filter_map(|(id, material)| {
                material
                    .texture
                    .iter()
                    .chain(&material.detail_texture)
                    .chain(material.noise.iter().flatten())
                    .any(|image| changed.contains(&image.id()))
                    .then_some(id)
            })
            .collect();
        for id in affected {
            materials
                .get_mut(id)
                .expect("registered texture consumer")
                .into_inner();
        }
    }
    textures.applied = Some(lod.texture_reduction);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::RenderAssetUsages,
        render::render_resource::{Extent3d, TextureDimension},
    };
    #[test]
    fn generated_model_mips_keep_native_per_byte_shifts() {
        let mut image = Image::new(
            Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            [255, 127, 63, 7].repeat(4),
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        generate(&mut image);
        assert_eq!(image.texture_descriptor.mip_level_count, 2);
        assert_eq!(&image.data.as_ref().unwrap()[16..], [252, 124, 60, 4]);
    }

    #[test]
    fn roads_limit_original_mips_before_texture_reduction_and_restore_high() {
        let mut image = Image::new_fill(
            Extent3d {
                width: 512,
                height: 512,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[255; 4],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        // Installed trdirtroad4.dds stores ten levels; RoadType requests three.
        image.texture_descriptor.mip_level_count = 10;
        for (reduction, base, count) in [(0, 0, 3), (1, 1, 2), (2, 2, 1), (0, 0, 3)] {
            assert!(select(&mut image, ROAD, false, reduction));
            let view = image.texture_view_descriptor.as_ref().unwrap();
            assert_eq!(view.base_mip_level, base);
            assert_eq!(view.mip_level_count, Some(count));
            assert_eq!(image.texture_descriptor.mip_level_count, 10);
        }
    }

    #[test]
    fn native_terrain_surface_keeps_five_bit_samples_and_only_three_mips() {
        let pixels: Vec<_> = (0..32_u8)
            .cycle()
            .take(32 * 32)
            .flat_map(|level| [level * 8 + 7, 255 - level * 8, 7, 0])
            .collect();
        let mut image = Image::new(
            Extent3d {
                width: 32,
                height: 32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        terrain_surface(&mut image);
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgb10a2Unorm);
        assert_eq!(image.texture_descriptor.mip_level_count, 3);
        let bytes = image.data.as_ref().unwrap();
        assert_eq!(bytes.len(), (32 * 32 + 16 * 16 + 8 * 8) * 4);
        let words: Vec<_> = bytes
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes(p.try_into().unwrap()))
            .collect();
        for (level, &word) in (0..32_u32).zip(&words) {
            // Integer cross-products independently prove identical normalized
            // samples to the native A1R5G5B5 word, including both endpoints.
            assert_eq!((word & 1023) * 31, level * 1023);
            assert_eq!(((word >> 10) & 1023) * 31, (31 - level) * 1023);
            assert_eq!((word >> 20) & 1023, 0);
            assert_eq!(word >> 30, 3);
        }
        // Two-dimensional box footprints: red [0,1;0,1] rounds to1 in mip1;
        // adjacent mip1 samples1/3 then average to2 in mip2.
        assert_eq!(words[32 * 32] & 1023, 33);
        assert_eq!(words[32 * 32 + 16 * 16] & 1023, 66);
        for (reduction, base, count) in [(0, 0, 3), (1, 1, 2), (2, 2, 1), (3, 2, 1)] {
            select(&mut image, 0, true, reduction);
            let view = image.texture_view_descriptor.as_ref();
            assert_eq!(view.map_or(0, |view| view.base_mip_level), base);
            assert_eq!(
                view.and_then(|view| view.mip_level_count).unwrap_or(3),
                count
            );
        }
    }
}
