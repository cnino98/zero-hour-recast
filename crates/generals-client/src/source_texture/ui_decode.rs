//! Decode the original BC1/2/3 top mip; keep GPU base atlases unchanged.
use bevy::{prelude::Image, render::render_resource::TextureFormat};
use std::error::Error;

pub(super) fn decode(source: &Image, dds: &[u8]) -> Result<Image, Box<dyn Error>> {
    let bc1 = match source.texture_descriptor.format {
        TextureFormat::Bc1RgbaUnorm | TextureFormat::Bc1RgbaUnormSrgb => true,
        TextureFormat::Bc2RgbaUnorm
        | TextureFormat::Bc2RgbaUnormSrgb
        | TextureFormat::Bc3RgbaUnorm
        | TextureFormat::Bc3RgbaUnormSrgb => false,
        format => return Err(format!("unsupported compressed UI atlas {format:?}").into()),
    };
    let retained = bevy::image::dds_buffer_to_image(
        dds,
        bevy::image::CompressedImageFormats::BC,
        source.texture_descriptor.format.is_srgb(),
    )?;
    if retained.texture_descriptor.format != source.texture_descriptor.format
        || retained.size() != source.size()
        || retained.data != source.data
    {
        return Err("original compressed UI atlas differs from its loaded DDS".into());
    }
    let mut rgba = image::load_from_memory_with_format(dds, image::ImageFormat::Dds)?.to_rgba8();
    if rgba.width() != source.width() || rgba.height() != source.height() {
        return Err("compressed UI atlas dimensions differ after decoding".into());
    }
    // image's DXT1 decoder returns RGB8. Native BC1 uses transparent selector 3
    // when color0 <= color1; restore that alpha from the unchanged original blocks.
    if bc1 {
        restore_bc1_alpha(source, rgba.as_mut())?;
    } else if matches!(
        source.texture_descriptor.format,
        TextureFormat::Bc3RgbaUnorm | TextureFormat::Bc3RgbaUnormSrgb
    ) {
        restore_bc3_alpha(source, rgba.as_mut())?;
    }
    Ok(Image::from_dynamic(
        image::DynamicImage::ImageRgba8(rgba),
        source.texture_descriptor.format.is_srgb(),
        source.asset_usage,
    ))
}

fn restore_bc1_alpha(source: &Image, rgba: &mut [u8]) -> Result<(), Box<dyn Error>> {
    const BLOCK_SIDE: usize = 4;
    const BLOCK_BYTES: usize = 8;
    const TRANSPARENT_SELECTOR: u32 = 3;
    let width = usize::try_from(source.width())?;
    let height = usize::try_from(source.height())?;
    let count = (width / BLOCK_SIDE) * (height / BLOCK_SIDE);
    let bytes = source
        .data
        .as_ref()
        .ok_or("BC1 atlas lacks CPU blocks")?
        .get(..count * BLOCK_BYTES)
        .ok_or("truncated BC1 atlas blocks")?;
    for (index, block) in bytes.chunks_exact(BLOCK_BYTES).enumerate() {
        let first = u16::from_le_bytes([block[0], block[1]]);
        let second = u16::from_le_bytes([block[2], block[3]]);
        if first > second {
            continue;
        }
        let selectors = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
        let left = (index % (width / BLOCK_SIDE)) * BLOCK_SIDE;
        let top = (index / (width / BLOCK_SIDE)) * BLOCK_SIDE;
        for pixel in 0..BLOCK_SIDE * BLOCK_SIDE {
            if (selectors >> (pixel * 2)) & TRANSPARENT_SELECTOR == TRANSPARENT_SELECTOR {
                let x = left + pixel % BLOCK_SIDE;
                let y = top + pixel / BLOCK_SIDE;
                rgba[(y * width + x) * 4 + 3] = 0;
            }
        }
    }
    Ok(())
}

fn restore_bc3_alpha(source: &Image, rgba: &mut [u8]) -> Result<(), Box<dyn Error>> {
    // DDSFileClass::Get_4x4_Block/Get_Pixel rounds interpolated alpha using
    // +3 before division by 7 and +2 before division by 5. image's decoder floors.
    const BLOCK_SIDE: usize = 4;
    const BLOCK_BYTES: usize = 16;
    let width = usize::try_from(source.width())?;
    let height = usize::try_from(source.height())?;
    let count = (width / BLOCK_SIDE) * (height / BLOCK_SIDE);
    let bytes = source
        .data
        .as_ref()
        .ok_or("BC3 atlas lacks CPU blocks")?
        .get(..count * BLOCK_BYTES)
        .ok_or("truncated BC3 atlas blocks")?;
    for (index, block) in bytes.chunks_exact(BLOCK_BYTES).enumerate() {
        let first = u16::from(block[0]);
        let second = u16::from(block[1]);
        let mut alpha = [block[0], block[1], 0, 0, 0, 0, 0, 255];
        if first > second {
            for entry in 2_u16..8 {
                alpha[usize::from(entry)] =
                    u8::try_from(((8 - entry) * first + (entry - 1) * second + 3) / 7)?;
            }
        } else {
            for entry in 2_u16..6 {
                alpha[usize::from(entry)] =
                    u8::try_from(((6 - entry) * first + (entry - 1) * second + 2) / 5)?;
            }
        }
        let selectors = u64::from_le_bytes([
            block[2], block[3], block[4], block[5], block[6], block[7], 0, 0,
        ]);
        let left = (index % (width / BLOCK_SIDE)) * BLOCK_SIDE;
        let top = (index / (width / BLOCK_SIDE)) * BLOCK_SIDE;
        for pixel in 0..BLOCK_SIDE * BLOCK_SIDE {
            let selector = usize::try_from((selectors >> (pixel * 3)) & 7)?;
            let x = left + pixel % BLOCK_SIDE;
            let y = top + pixel / BLOCK_SIDE;
            rgba[(y * width + x) * 4 + 3] = alpha[selector];
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
