use super::*;
use bevy::{asset::RenderAssetUsages, render::render_resource::TextureFormat};
use num_traits::ToPrimitive;

fn atlas() -> Image {
    let mut pixels = vec![0; 6 * 4 * 4];
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = index % 6;
        let y = index / 6;
        pixel.copy_from_slice(&[
            u8::try_from(index * 7).unwrap(),
            u8::try_from(x * 31).unwrap(),
            u8::try_from(y * 61).unwrap(),
            if (1..5).contains(&x) && (1..3).contains(&y) {
                255
            } else {
                0
            },
        ]);
    }
    Image::new(
        Extent3d {
            width: 6,
            height: 4,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

fn sample_row(image: &Image, row: u32, u: f32) -> Vec4 {
    let x = u
        .mul_add(image.width().to_f32().unwrap(), -0.5)
        .clamp(0.0, (image.width() - 1).to_f32().unwrap());
    let left = x.floor().to_u32().unwrap();
    let right = (left + 1).min(image.width() - 1);
    let pixels = image.data.as_ref().unwrap();
    let pixel = |column| {
        let offset = usize::try_from((row * image.width() + column) * 4).unwrap();
        Vec4::from_array(std::array::from_fn(|channel| {
            f32::from(pixels[offset + channel])
        }))
    };
    pixel(left).lerp(pixel(right), x - left.to_f32().unwrap())
}

fn assert_exact_pixels(source: &Image, cropped: &Image, min: UVec2) {
    let stride = usize::try_from(source.width()).unwrap() * 4;
    let start = usize::try_from(min.y).unwrap() * stride + usize::try_from(min.x).unwrap() * 4;
    let width = usize::try_from(cropped.width()).unwrap() * 4;
    for (y, row) in cropped
        .data
        .as_ref()
        .unwrap()
        .chunks_exact(width)
        .enumerate()
    {
        let offset = start + y * stride;
        assert_eq!(row, &source.data.as_ref().unwrap()[offset..offset + width]);
    }
}

#[test]
fn exact_crop_preserves_all_channels_dimensions_and_interior_uv_slope() {
    let source = atlas();
    let region = Rect::new(1.0, 1.0, 5.0, 3.0);
    let cropped = crop(&source, region).unwrap();
    assert_eq!(cropped.size(), region.size().as_uvec2());
    assert_exact_pixels(&source, &cropped, region.min.as_uvec2());
    assert_eq!(cropped.texture_descriptor.mip_level_count, 1);
    for y in 0..2 {
        for x in 0..4 {
            assert_eq!(
                cropped.get_color_at(x, y).unwrap(),
                source.get_color_at(x + 1, y + 1).unwrap()
            );
        }
        for u in [0.25, 0.5, 0.75] {
            assert_eq!(
                sample_row(&cropped, y, u),
                sample_row(&source, y + 1, u.mul_add(4.0, 1.0) / 6.0)
            );
        }
    }
    let ImageSampler::Descriptor(sampler) = &cropped.sampler else {
        panic!("crop sampler missing")
    };
    assert_eq!(sampler.address_mode_u, ImageAddressMode::ClampToEdge);
    assert_eq!(sampler.address_mode_v, ImageAddressMode::ClampToEdge);
    assert_eq!(region, Rect::new(1.0, 1.0, 5.0, 3.0));
}

#[test]
fn enlarged_flipped_edges_and_single_texels_do_not_sample_neighbor_alpha() {
    for region in [Rect::new(1.0, 1.0, 5.0, 3.0), Rect::new(1.0, 1.0, 2.0, 2.0)] {
        let mut source = atlas();
        if region.size().as_uvec2().x == 1 {
            source.data.as_mut().unwrap()[8 * 4 + 3] = 0;
        }
        let cropped = crop(&source, region).unwrap();
        for scale in [1.0, 2.0, 4.5] {
            let edge = 0.5 / (region.width() * scale);
            for flipped in [false, true] {
                for u in [edge, 1.0 - edge] {
                    let u = if flipped { 1.0 - u } else { u };
                    assert_eq!(sample_row(&cropped, 0, u).w.to_bits(), 255.0_f32.to_bits());
                    if scale > 1.0 {
                        let old = sample_row(&source, 1, (region.min.x + u * region.width()) / 6.0);
                        assert!(old.w < 255.0);
                    }
                }
            }
        }
    }
}

#[test]
fn every_loaded_mapped_region_is_cached_without_a_control_name_whitelist() {
    let original = atlas();
    let mut textures = BTreeMap::from([("fixture.tga".into(), original.clone())]);
    let pictures = ["unknown-button", "unknown-list", "unknown-radio"]
        .map(|name| {
            (
                name.into(),
                Picture {
                    texture: "fixture.tga".into(),
                    rect: Rect::new(1.0, 1.0, 5.0, 3.0),
                    uv: Rect::new(1.0 / 6.0, 0.25, 5.0 / 6.0, 0.75),
                    status: "NONE".into(),
                },
            )
        })
        .into_iter()
        .collect();
    cache(
        &generals_assets::virtual_assets::VirtualAssets::from_layers(Vec::new()),
        &mut textures,
        &pictures,
    )
    .unwrap();
    assert_eq!(textures.len(), 4);
    assert_eq!(textures["fixture.tga"].data, original.data);
    for name in ["unknown-button", "unknown-list", "unknown-radio"] {
        let cropped = &textures[&key(name)];
        assert_exact_pixels(&original, cropped, UVec2::new(1, 1));
        assert_eq!(cropped.size(), UVec2::new(4, 2));
    }
}

#[test]
fn declared_atlas_dimensions_preserve_half_texel_uvs_on_smaller_dds() {
    let source = atlas();
    let picture = Picture {
        texture: "fixture.tga".into(),
        rect: Rect::new(1.0, 1.0, 9.0, 7.0),
        uv: Rect::new(1.0 / 12.0, 1.0 / 8.0, 9.0 / 12.0, 7.0 / 8.0),
        status: "NONE".into(),
    };
    let region = picture.atlas_rect(source.size_f32());
    assert_eq!(region, Rect::new(0.5, 0.5, 4.5, 3.5));
    assert_eq!(picture.rect.size(), Vec2::new(8.0, 6.0));
    let cropped = crop(&source, region).unwrap();
    assert_eq!(cropped.size(), UVec2::new(5, 4));
    assert_exact_pixels(&source, &cropped, UVec2::ZERO);
    let rect = picture.sampling_rect(source.size_f32());
    assert_eq!(rect, Rect::new(0.5, 0.5, 4.5, 3.5));
    // Normalizing by different texture widths can differ by a float ULP.
    // Compare the resulting eight-bit UI pixels, retaining exact copied texels and UV bounds above.
    for u in [0.0, 0.125, 0.5, 0.875, 1.0] {
        let offset = u * rect.width();
        let x = rect.min.x + offset;
        assert_eq!(
            sample_row(&cropped, 1, x / 5.0).round().as_uvec4(),
            sample_row(&source, 1, x / 6.0).round().as_uvec4()
        );
    }
}

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/control_bar/image_sampling/tests/installed_items.rs"
));
