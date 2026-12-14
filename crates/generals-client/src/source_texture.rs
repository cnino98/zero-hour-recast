//! Installed texture lookup following `TextureLoadTaskClass::Load` (DDS, then TGA).
use bevy::{
    asset::RenderAssetUsages,
    image::{
        CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
        ImageSamplerDescriptor, ImageType, TextureFormatPixelInfo,
    },
    prelude::Image,
};
use generals_assets::{AssetError, virtual_assets::VirtualAssets};
use std::error::Error;
pub mod filtering;
pub mod levels;
pub mod terrain_filter;

pub fn load(assets: &VirtualAssets, name: &str) -> Result<Image, Box<dyn Error>> {
    read(assets, name, false)?.ok_or_else(|| {
        format!("cannot load original texture {name}: DDS and TGA are absent").into()
    })
}

/// WW3D materials and particles bind the native missing surface when both files are absent.
/// # Errors
/// Preserves I/O and texture decoding errors; only absent files use the surface.
pub fn load_w3d(assets: &VirtualAssets, name: &str) -> Result<Image, Box<dyn Error>> {
    if let Some(image) = read(assets, name, true)? {
        return Ok(image);
    }
    eprintln!("Original W3D texture absent: {name}; binding native MissingTexture");
    Ok(missing_mesh_texture())
}

fn read(assets: &VirtualAssets, name: &str, model: bool) -> Result<Option<Image>, Box<dyn Error>> {
    let mut failures = Vec::new();
    for extension in ["dds", "tga"] {
        let asset = match texture_asset(assets, name, extension) {
            Ok(asset) => asset,
            Err(AssetError::Missing(_)) => continue,
            Err(error) => return Err(error.into()),
        };
        let path = asset.path;
        let bytes = asset.bytes;
        match Image::from_buffer(
            &bytes,
            ImageType::Extension(extension),
            CompressedImageFormats::BC,
            true,
            sampler(),
            RenderAssetUsages::default(),
        ) {
            Ok(mut image) => {
                if model && extension == "tga" {
                    levels::generate(&mut image);
                }
                return Ok(Some(image));
            }
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    if failures.is_empty() {
        Ok(None)
    } else {
        Err(format!(
            "cannot load original texture {name}: {}",
            failures.join("; ")
        )
        .into())
    }
}

fn texture_asset(
    assets: &VirtualAssets,
    name: &str,
    extension: &str,
) -> Result<generals_assets::virtual_assets::Asset, AssetError> {
    let path = if name.contains('/') || name.contains('\\') {
        name.to_owned()
    } else {
        format!("art/textures/{name}")
    };
    let stem = path
        .rsplit_once('.')
        .map_or(path.as_str(), |(stem, _)| stem);
    let path = format!("{stem}.{extension}");
    if name.contains('/') || name.contains('\\') {
        return assets.read(&path);
    }
    let localized = format!(
        "data/english/art/textures/{stem}.{extension}",
        stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem)
    );
    match assets.read(&localized) {
        Err(AssetError::Missing(_)) => assets.read(&path),
        result => result,
    }
}

mod ui_decode;

/// Decode a compressed mapped-image atlas for exact region sampling boundaries.
/// The original GPU atlas remains intact for native UV/rotated icon consumers.
/// # Errors
/// Preserves original lookup and DDS decode errors, without substituting TGA data.
pub fn ui_pixels(
    assets: &VirtualAssets,
    name: &str,
    source: &Image,
) -> Result<Image, Box<dyn Error>> {
    let bytes = texture_asset(assets, name, "dds")?.bytes;
    ui_decode::decode(source, &bytes)
}

fn sampler() -> ImageSampler {
    ImageSampler::Descriptor(filtering::sampler())
}

fn missing_mesh_texture() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    // MissingTexture::_Init declares A8R8G8B8 0x7FFF00FF and MIP_LEVELS_ALL.
    // Its last row is uninitialized due to the native row-pointer reset. Fill
    // every row with the declared color instead of reproducing undefined memory.
    const TEXTURE_EXTENT: u32 = 128;
    const MIP_LEVELS: u32 = 8;
    let mut image = Image::new_uninit(
        Extent3d {
            width: TEXTURE_EXTENT,
            height: TEXTURE_EXTENT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    let mut bytes = Vec::with_capacity(87_380);
    for level in 0..MIP_LEVELS {
        let extent = TEXTURE_EXTENT >> level;
        for _ in 0..extent * extent {
            bytes.extend_from_slice(&[255, 0, 255, 127]);
        }
    }
    image.texture_descriptor.mip_level_count = MIP_LEVELS;
    image.sampler = sampler();
    image.data = Some(bytes);
    image
}

pub fn load_terrain(
    assets: &VirtualAssets,
    name: &str,
    extent: u32,
) -> Result<Image, Box<dyn Error>> {
    let mut image = load_terrain_pixels(assets, name, extent)?;
    levels::terrain_surface(&mut image);
    Ok(image)
}

/// Original unquantized `TileData` pixels, also used by radar's CPU mip averages.
pub fn load_terrain_pixels(
    assets: &VirtualAssets,
    name: &str,
    extent: u32,
) -> Result<Image, Box<dyn Error>> {
    let bytes = assets.read(name)?.bytes;
    // WorldHeightMap::readTexClass/readTiles read bottom-origin TGA directly.
    if bytes
        .get(17)
        .is_none_or(|descriptor| descriptor & 0x30 != 0)
    {
        return Err(format!("unsupported terrain TGA origin: {name}").into());
    }
    let mut image = Image::from_buffer(
        &bytes,
        ImageType::Extension("tga"),
        CompressedImageFormats::NONE,
        false,
        ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            ..Default::default()
        }),
        RenderAssetUsages::default(),
    )?;
    if image.width() < extent || image.height() < extent {
        return Err(
            format!("terrain texture {name} is smaller than source class extent {extent}").into(),
        );
    }
    let pixel_size = image.texture_descriptor.format.pixel_size()?;
    let row_bytes = usize::try_from(extent)?
        .checked_mul(pixel_size)
        .ok_or("terrain row size overflow")?;
    let original_row = usize::try_from(image.width())?
        .checked_mul(pixel_size)
        .ok_or("terrain image size overflow")?;
    let start_row = usize::try_from(image.height() - extent)?;
    let data = image.data.take().ok_or("terrain image lacks pixels")?;
    let mut cropped = Vec::with_capacity(row_bytes * usize::try_from(extent)?);
    for row in start_row..start_row + usize::try_from(extent)? {
        cropped.extend_from_slice(
            data.get(row * original_row..row * original_row + row_bytes)
                .ok_or("truncated terrain pixels")?,
        );
    }
    image.texture_descriptor.size.width = extent;
    image.texture_descriptor.size.height = extent;
    image.data = Some(cropped);
    Ok(image)
}

/// `W3DAssetManager::Remap_Palette` / `remapAlphaTexture32Bit` for original ZHC art.
pub fn recolor(
    image: &Image,
    color: [f32; 3],
    palette_only: bool,
) -> Result<Image, Box<dyn Error>> {
    use bevy::{
        color::{ColorToPacked, Hsva, Srgba},
        render::render_resource::TextureFormat,
    };
    if !matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    ) {
        return Err("house texture needs uncompressed RGBA pixels".into());
    }
    // The source surface is already RGBA8; keep its encoded bytes and sampler.
    // Bevy's Image::convert does not accept Rgba8Unorm as an output format.
    let mut image = image.clone();
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    let bytes = image
        .data
        .as_mut()
        .ok_or("house texture has no CPU pixels")?;
    let rgba = |rgb: [f32; 3]| {
        let values = rgb.map(|value| (value.clamp(0.0, 1.0) * 255.0).trunc() / 255.0);
        Srgba::new(values[0], values[1], values[2], 1.0).to_u8_array()
    };
    if palette_only {
        const SCALE: [u8; 16] = [
            255, 239, 223, 211, 195, 174, 167, 151, 135, 123, 107, 91, 79, 63, 47, 35,
        ];
        let palette = bytes.get_mut(..64).ok_or("short house color palette")?;
        for (pixel, scale) in palette.chunks_exact_mut(4).zip(SCALE) {
            pixel.copy_from_slice(&rgba(
                color.map(|channel| channel * f32::from(scale) / 255.0),
            ));
        }
    } else {
        let target = Hsva::from(Srgba::new(color[0], color[1], color[2], 1.0));
        for pixel in bytes.chunks_exact_mut(4) {
            if pixel[3] != 255 {
                let mut hsv = Hsva::from(Srgba::new(
                    f32::from(pixel[0]) / 255.0,
                    f32::from(pixel[1]) / 255.0,
                    f32::from(pixel[2]) / 255.0,
                    1.0,
                ));
                hsv.hue = target.hue;
                hsv.saturation *= target.saturation;
                let rgb = Srgba::from(hsv);
                pixel.copy_from_slice(&rgba([rgb.red, rgb.green, rgb.blue]));
            }
            pixel[3] = 255;
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::{load, load_w3d, read, recolor};
    use bevy::{
        asset::RenderAssetUsages,
        prelude::Image,
        render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    };

    #[test]
    fn w3d_texture_fallback_is_only_for_absent_dds_and_tga() {
        use generals_assets::virtual_assets::{Layer, VirtualAssets};
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };

        let root = std::env::temp_dir().join("generals-client-tests");
        fs::create_dir_all(&root).unwrap();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = root.join(format!("{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::create_dir_all(path.join("art/textures")).unwrap();
        let assets = VirtualAssets::from_layers(vec![Layer::Loose(path.clone())]);

        assert!(read(&assets, "missing", true).unwrap().is_none());
        assert!(load(&assets, "missing").is_err());
        let missing = load_w3d(&assets, "missing").unwrap();
        assert_eq!(
            missing.texture_descriptor.size,
            Extent3d {
                width: 128,
                height: 128,
                depth_or_array_layers: 1
            }
        );
        assert_eq!(missing.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(missing.texture_descriptor.mip_level_count, 8);
        let bytes = missing.data.unwrap();
        assert_eq!(bytes.len(), 87_380);
        assert!(
            bytes
                .chunks_exact(4)
                .all(|pixel| pixel == [255, 0, 255, 127])
        );

        for extension in ["dds", "tga"] {
            let file = path.join(format!("art/textures/corrupt.{extension}"));
            fs::write(&file, [0_u8; 4]).unwrap();
            assert!(read(&assets, "corrupt", true).is_err());
            assert!(load_w3d(&assets, "corrupt").is_err());
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn terrain_reader_keeps_raw_radar_pixels_separate_from_native_gpu_surface() {
        use generals_assets::virtual_assets::{Layer, VirtualAssets};
        use std::{
            fs,
            time::{SystemTime, UNIX_EPOCH},
        };
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("terrain-surface-{}-{unique}", std::process::id()));
        fs::create_dir_all(path.join("art/terrain")).unwrap();
        // Source bottom-origin uncompressed BGRA TGA. Deliberately non-five-bit
        // channels and zero alpha expose both terrain conversion boundaries.
        let mut bytes = vec![0_u8; 18];
        bytes[2] = 2;
        bytes[12] = 4;
        bytes[14] = 4;
        bytes[16] = 32;
        bytes[17] = 8;
        bytes.extend([63, 127, 255, 0].repeat(16));
        fs::write(path.join("art/terrain/surface.tga"), bytes).unwrap();
        let assets = VirtualAssets::from_layers(vec![Layer::Loose(path.clone())]);
        let raw = super::load_terrain_pixels(&assets, "art/terrain/surface.tga", 4).unwrap();
        assert_eq!(raw.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(raw.texture_descriptor.mip_level_count, 1);
        assert_eq!(raw.data.as_ref().unwrap(), &[255, 127, 63, 0].repeat(16));
        let gpu = super::load_terrain(&assets, "art/terrain/surface.tga", 4).unwrap();
        assert_eq!(gpu.texture_descriptor.format, TextureFormat::Rgb10a2Unorm);
        assert_eq!(gpu.texture_descriptor.mip_level_count, 3);
        assert_eq!(gpu.data.as_ref().unwrap().len(), (16 + 4 + 1) * 4);
        let word = u32::from_le_bytes(gpu.data.as_ref().unwrap()[..4].try_into().unwrap());
        assert_eq!(
            [
                word & 1023,
                (word >> 10) & 1023,
                (word >> 20) & 1023,
                word >> 30
            ],
            [1023, 495, 231, 3]
        );
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn house_alpha_is_a_hue_mask_not_a_blend_amount() {
        let image = Image::new(
            Extent3d {
                width: 3,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![0, 0, 255, 0, 0, 255, 0, 255, 0, 0, 128, 254],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        let colored = recolor(&image, [1.0, 0.0, 0.0], false).expect("RGBA house texture");
        assert_eq!(
            colored.data,
            Some(vec![255, 0, 0, 255, 0, 255, 0, 255, 128, 0, 0, 255])
        );
    }
}
