#[cfg(local_validation)]
mod dynamic {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/tree_buffer/tests/dynamic.rs"
    ));
}
#[cfg(local_validation)]
use super::data::Data;
use super::state::Buffer;
#[cfg(local_validation)]
use super::state::Topple;
#[cfg(local_validation)]
use generals_sim::collision_geometry::{Geometry, Shape};
use generals_sim::skirmish::map_scripts::Breeze;
#[cfg(local_validation)]
use std::sync::Arc;

#[cfg(local_validation)]
include!(concat!(
    env!("GENERALS_LOCAL_VALIDATION"),
    "/client/tree_buffer/tests/installed_items.rs"
));

pub(super) fn breeze() -> Breeze {
    Breeze {
        direction: [1.0, 0.0],
        intensity: 0.2,
        lean: 0.1,
        randomness: 0.5,
        period: 300,
        version: 0,
    }
}

#[test]
fn tree_tga_missing_lookup_does_not_hide_corrupt_or_unreadable_assets() {
    use generals_assets::virtual_assets::{Layer, VirtualAssets};
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir()
        .join("generals-client-tests")
        .join(format!("tree-tga-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(root.join("art/terrain")).unwrap();
    std::fs::create_dir_all(root.join("art/textures")).unwrap();
    let terrain = root.join("art/terrain/check.tga");
    std::fs::write(&terrain, [0_u8; 3]).unwrap();
    let mut tga = vec![0_u8; 18 + 64 * 64 * 3];
    tga[2] = 2;
    tga[12] = 64;
    tga[14] = 64;
    tga[16] = 24;
    std::fs::write(root.join("art/textures/check.tga"), tga).unwrap();
    let assets = VirtualAssets::from_layers(vec![Layer::Loose(root.clone())]);
    let corrupt = super::atlas::Texture::load(&assets, "check.tga");
    std::fs::remove_file(terrain).unwrap();
    let fallback = super::atlas::Texture::load(&assets, "check.tga");
    std::fs::remove_dir_all(&root).unwrap();
    let unreadable = super::atlas::Texture::load(&assets, "check.tga");
    assert!(corrupt.is_err());
    assert_eq!(fallback.unwrap().width, 1);
    assert!(unreadable.is_err());
}

#[test]
fn atlas_image_preserves_full_mip_payload_at_native_512_and_2048_extents() {
    use bevy::{
        asset::RenderAssetUsages,
        image::{ImageAddressMode, ImageFilterMode, ImageSampler},
        render::render_resource::{TextureDimension, TextureFormat},
    };
    // Constant quadrants remain unchanged down to 2x2; the last pixel is their
    // rounded RGBA box average [91,102,113,124], independently calculated.
    let quadrants = [
        [1, 3, 5, 7],
        [20, 40, 60, 80],
        [100, 120, 140, 160],
        [241, 243, 245, 247],
    ];
    for extent in [512_usize, 2048] {
        let mut rgba = Vec::with_capacity(extent * extent * 4);
        for y in 0..extent {
            for x in 0..extent {
                rgba.extend_from_slice(
                    &quadrants[usize::from(x >= extent / 2) + 2 * usize::from(y >= extent / 2)],
                );
            }
        }
        let atlas = super::atlas::Atlas {
            extent,
            origins: vec![[0, 0]],
            rgba,
        };
        let image = super::atlas_image(&atlas);
        assert_eq!(image.width(), u32::try_from(extent).unwrap());
        assert_eq!(image.height(), u32::try_from(extent).unwrap());
        assert_eq!(image.texture_descriptor.dimension, TextureDimension::D2);
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(image.texture_descriptor.mip_level_count, extent.ilog2() + 1);
        assert_eq!(
            image.asset_usage,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD
        );
        let bytes = image.data.as_ref().unwrap();
        assert_eq!(&bytes[..atlas.rgba.len()], atlas.rgba);
        let mut offset = 0;
        let mut width = extent;
        loop {
            let length = width * width * 4;
            let level = &bytes[offset..offset + length];
            for (index, pixel) in level.chunks_exact(4).enumerate() {
                let expected = if width == 1 {
                    [91, 102, 113, 124]
                } else {
                    quadrants[usize::from(index % width >= width / 2)
                        + 2 * usize::from(index / width >= width / 2)]
                };
                assert_eq!(
                    pixel, expected,
                    "atlas{extent} mip width{width} pixel{index}"
                );
            }
            offset += length;
            if width == 1 {
                break;
            }
            width /= 2;
        }
        assert_eq!(offset, bytes.len());
        let ImageSampler::Descriptor(sampler) = image.sampler else {
            panic!("native atlas sampler");
        };
        assert_eq!(sampler.address_mode_u, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.address_mode_v, ImageAddressMode::ClampToEdge);
        assert_eq!(sampler.mag_filter, ImageFilterMode::Linear);
        assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
        // W3DTreeTexture clamps U/V but keeps the stock Bilinear mode's point mip selection.
        assert_eq!(sampler.mipmap_filter, ImageFilterMode::Nearest);
    }
}

#[test]
fn unchanged_tree_draw_avoids_material_events_without_stopping_sway() {
    use crate::world::tree_material::{Parameters, TreeMaterial};
    use bevy::{asset::AssetPlugin, prelude::*};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<TreeMaterial>();
    let handle = app
        .world_mut()
        .resource_mut::<Assets<TreeMaterial>>()
        .add(TreeMaterial {
            parameters: Parameters {
                sway: [Vec4::ZERO; 11],
                shroud_offset: Vec4::ZERO,
                shroud_scale: Vec4::ONE,
            },
            atlas: Handle::default(),
            shroud: None,
        });
    app.update();
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<TreeMaterial>>>()
        .clear();
    let mut buffer = Buffer::new([1000.0; 2]);
    let mut wind = breeze();
    let mut random_calls = 0;
    // A paused draw still initializes a changed breeze. An unchanged paused
    // draw emits nothing, while the following fractional step must advance.
    for (ratio, version, changed, calls) in [
        (0.0, 0, true, 20),
        (0.0, 0, false, 20),
        (0.25, 0, true, 20),
        (0.0, 1, true, 40),
        (0.0, 1, false, 40),
    ] {
        wind.version = version;
        let sway = buffer
            .draw(
                &wind,
                ratio,
                |low, high| {
                    random_calls += 1;
                    (low + high) * 0.5
                },
                |_| false,
            )
            .map(|value| Vec3::from_array(value).extend(0.0));
        super::update_material(
            &mut app.world_mut().resource_mut::<Assets<TreeMaterial>>(),
            &handle,
            sway,
            None,
            [0.0; 2],
            [1.0; 2],
        );
        app.update();
        let events: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<AssetEvent<TreeMaterial>>>()
            .drain()
            .filter_map(|event| match event {
                AssetEvent::Modified { id } => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(
            events,
            if changed {
                vec![handle.id()]
            } else {
                Vec::new()
            }
        );
        assert_eq!(random_calls, calls);
        let material = app
            .world()
            .resource::<Assets<TreeMaterial>>()
            .get(&handle)
            .unwrap();
        let bits = material
            .parameters
            .sway
            .map(|value| value.to_array().map(f32::to_bits));
        assert_eq!(bits, sway.map(|value| value.to_array().map(f32::to_bits)));
    }
}

#[test]
fn tree_material_keeps_fog_mapping_and_signed_zero_updates() {
    use crate::world::tree_material::{Parameters, TreeMaterial};
    use bevy::{asset::AssetPlugin, prelude::*};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<TreeMaterial>();
    let handle = app
        .world_mut()
        .resource_mut::<Assets<TreeMaterial>>()
        .add(TreeMaterial {
            parameters: Parameters {
                sway: [Vec4::ZERO; 11],
                shroud_offset: Vec4::ZERO,
                shroud_scale: Vec4::ONE,
            },
            atlas: Handle::default(),
            shroud: None,
        });
    app.update();
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<TreeMaterial>>>()
        .clear();
    // Fog identity/mapping changes must also reach the renderer, even when
    // sway is stationary; preserve signed-zero shader bytes as well.
    for (shroud, offset, scale) in [
        (Some(Handle::<Image>::default()), [0.0; 2], [1.0; 2]),
        (None, [0.5, 0.0], [1.0; 2]),
        (None, [0.5, 0.0], [2.0, 1.0]),
        (None, [0.5, -0.0], [2.0, 1.0]),
    ] {
        let sway = app
            .world()
            .resource::<Assets<TreeMaterial>>()
            .get(&handle)
            .unwrap()
            .parameters
            .sway;
        super::update_material(
            &mut app.world_mut().resource_mut::<Assets<TreeMaterial>>(),
            &handle,
            sway,
            shroud.clone(),
            offset,
            scale,
        );
        app.update();
        let modified: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<AssetEvent<TreeMaterial>>>()
            .drain()
            .filter_map(|event| match event {
                AssetEvent::Modified { id } => Some(id),
                _ => None,
            })
            .collect();
        assert_eq!(modified, [handle.id()]);
        let material = app
            .world()
            .resource::<Assets<TreeMaterial>>()
            .get(&handle)
            .unwrap();
        assert_eq!(material.shroud, shroud);
        assert_eq!(
            material
                .parameters
                .shroud_offset
                .to_array()
                .map(f32::to_bits),
            [offset[0], offset[1], 0.0, 0.0].map(f32::to_bits)
        );
        assert_eq!(
            material
                .parameters
                .shroud_scale
                .to_array()
                .map(f32::to_bits),
            [scale[0], scale[1], 0.0, 0.0].map(f32::to_bits)
        );
    }
}
