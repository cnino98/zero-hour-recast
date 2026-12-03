use super::*;
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
};

fn dds(fourcc: [u8; 4], block: &[u8]) -> Vec<u8> {
    // Independent minimal legacy DDS header: one 4×4 top mip, FOURCC pixels.
    let mut bytes = vec![0; 128];
    bytes[..4].copy_from_slice(b"DDS ");
    for (offset, value) in [
        (4, 124_u32),
        (8, 0x81007),
        (12, 4),
        (16, 4),
        (20, u32::try_from(block.len()).unwrap()),
        (28, 1),
        (76, 32),
        (80, 4),
        (108, 0x1000),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes[84..88].copy_from_slice(&fourcc);
    bytes.extend_from_slice(block);
    bytes
}

fn original(bytes: &[u8]) -> Image {
    Image::from_buffer(
        bytes,
        ImageType::Extension("dds"),
        CompressedImageFormats::BC,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .unwrap()
}

fn pixels(bytes: &[u8]) -> Vec<[u8; 4]> {
    let source = original(bytes);
    let blocks = source.data.clone();
    let decoded = decode(&source, bytes).unwrap();
    assert_eq!(source.data, blocks);
    assert!(source.texture_descriptor.format.is_compressed());
    assert_eq!(
        decoded.texture_descriptor.format,
        TextureFormat::Rgba8UnormSrgb
    );
    assert_eq!(decoded.texture_descriptor.mip_level_count, 1);
    decoded
        .data
        .unwrap()
        .chunks_exact(4)
        .map(|pixel| pixel.try_into().unwrap())
        .collect()
}

#[test]
fn bc1_retains_four_color_mode_and_restores_transparent_selector() {
    let opaque = dds(*b"DXT1", &[0x00, 0xf8, 0xe0, 0x07, 0xe4, 0xe4, 0xe4, 0xe4]);
    let rgba = pixels(&opaque);
    for row in rgba.chunks_exact(4) {
        assert_eq!(
            row,
            [
                [255, 0, 0, 255],
                [0, 255, 0, 255],
                [170, 85, 0, 255],
                [85, 170, 0, 255]
            ]
        );
    }
    let transparent = dds(*b"DXT1", &[0, 0, 255, 255, 0xe4, 0xe4, 0xe4, 0xe4]);
    for row in pixels(&transparent).chunks_exact(4) {
        assert_eq!(
            row,
            [
                [0, 0, 0, 255],
                [255, 255, 255, 255],
                [128, 128, 128, 255],
                [0, 0, 0, 0]
            ]
        );
    }
}

#[test]
fn bc2_preserves_every_explicit_alpha_nibble() {
    let mut block = vec![0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe];
    block.extend_from_slice(&[0x00, 0xf8, 0xe0, 0x07, 0, 0, 0, 0]);
    let rgba = pixels(&dds(*b"DXT3", &block));
    for (pixel, alpha) in rgba.iter().zip([
        0, 17, 34, 51, 68, 85, 102, 119, 136, 153, 170, 187, 204, 221, 238, 255,
    ]) {
        assert_eq!(*pixel, [255, 0, 0, alpha]);
    }
}

#[test]
fn bc3_preserves_both_interpolated_alpha_modes_and_endpoint_order() {
    for (first, second, expected) in [
        (210, 0, [210, 0, 180, 150, 120, 90, 60, 30]),
        (0, 200, [0, 200, 40, 80, 120, 160, 0, 255]),
        // Non-divisible endpoints distinguish the pinned source rounding from floor.
        (255, 0, [255, 0, 219, 182, 146, 109, 73, 36]),
        (1, 254, [1, 254, 52, 102, 153, 203, 0, 255]),
    ] {
        let selectors = (0_u64..16).fold(0, |bits, index| bits | ((index % 8) << (index * 3)));
        let mut block = vec![first, second];
        block.extend_from_slice(&selectors.to_le_bytes()[..6]);
        block.extend_from_slice(&[0x00, 0xf8, 0xe0, 0x07, 0, 0, 0, 0]);
        let rgba = pixels(&dds(*b"DXT5", &block));
        for (index, pixel) in rgba.iter().enumerate() {
            assert_eq!(*pixel, [255, 0, 0, expected[index % 8]]);
        }
    }
}

#[test]
fn changed_source_blocks_or_dds_format_are_rejected_without_substitution() {
    let bytes = dds(*b"DXT1", &[0, 0, 255, 255, 0, 0, 0, 0]);
    let mut source = original(&bytes);
    source.data.as_mut().unwrap()[0] = 1;
    assert!(decode(&source, &bytes).is_err());
    let mut source = original(&bytes);
    source.texture_descriptor.format = TextureFormat::Bc3RgbaUnormSrgb;
    assert!(decode(&source, &bytes).is_err());
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/source_texture/ui_decode/tests/installed_items.rs"
));
