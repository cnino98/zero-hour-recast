use super::*;

#[test]
fn native_default_and_preference_modes_preserve_texture_bounds() {
    for (name, spatial, mip, maximum) in [
        (
            None,
            ImageFilterMode::Linear,
            ImageFilterMode::Nearest,
            2.0_f32,
        ),
        (
            Some("BILINEAR"),
            ImageFilterMode::Linear,
            ImageFilterMode::Nearest,
            2.0,
        ),
        (
            Some("Trilinear"),
            ImageFilterMode::Linear,
            ImageFilterMode::Linear,
            2.0,
        ),
        (
            Some("Point"),
            ImageFilterMode::Nearest,
            ImageFilterMode::Nearest,
            2.0,
        ),
        (
            Some("None"),
            ImageFilterMode::Nearest,
            ImageFilterMode::Nearest,
            0.0,
        ),
        (
            Some("invalid"),
            ImageFilterMode::Nearest,
            ImageFilterMode::Nearest,
            0.0,
        ),
    ] {
        let mut descriptor = sampler();
        descriptor.address_mode_u = ImageAddressMode::ClampToEdge;
        descriptor.lod_max_clamp = 2.0;
        Settings::parse(name, 2).apply(&mut descriptor, 0);
        assert_eq!(descriptor.min_filter, spatial);
        assert_eq!(descriptor.mag_filter, spatial);
        assert_eq!(descriptor.mipmap_filter, mip);
        assert_eq!(descriptor.lod_max_clamp.to_bits(), maximum.to_bits());
        assert_eq!(descriptor.address_mode_u, ImageAddressMode::ClampToEdge);
    }
}

#[test]
fn anisotropy_uses_native_highest_bit_and_only_stage_zero() {
    for (value, expected) in [
        (-1, 2),
        (0, 2),
        (3, 2),
        (7, 4),
        (15, 8),
        (16, 16),
        (100, 16),
    ] {
        let settings = Settings::parse(Some("Anisotropic"), value);
        for stage in [0, 1] {
            let mut descriptor = sampler();
            settings.apply(&mut descriptor, stage);
            assert_eq!(
                descriptor.anisotropy_clamp,
                if stage == 0 { expected } else { 1 }
            );
            assert_eq!(descriptor.min_filter, ImageFilterMode::Linear);
            assert_eq!(descriptor.mag_filter, ImageFilterMode::Linear);
            assert_eq!(descriptor.mipmap_filter, ImageFilterMode::Linear);
        }
    }
}

#[test]
fn terrain_blend_preserves_spatial_filter_and_native_second_stage_mips() {
    let mut image = Image::default();
    let mut descriptor = super::super::terrain_filter::surface(false, false);
    descriptor.lod_max_clamp = 2.0;
    image.sampler = ImageSampler::Descriptor(descriptor);
    let detail = terrain_blend_sampler(&image).unwrap();
    assert_eq!(detail.min_filter, ImageFilterMode::Nearest);
    assert_eq!(detail.mag_filter, ImageFilterMode::Nearest);
    assert_eq!(detail.mipmap_filter, ImageFilterMode::Linear);
    assert_eq!(detail.lod_max_clamp.to_bits(), 2.0_f32.to_bits());
    image.sampler = super::super::terrain_filter::noise();
    assert!(detail_sampler(&image, Settings::parse(Some("Anisotropic"), 16)).is_none());
}

#[test]
fn roads_only_override_mips_for_the_native_dual_noise_shader() {
    for trilinear in [false, true] {
        let image = Image {
            sampler: ImageSampler::Descriptor(road_sampler(
                &super::super::terrain_filter::surface(true, trilinear),
            )),
            ..Default::default()
        };
        let mut material = SourceMaterial::new(
            [1.0; 3],
            [1.0; 3],
            [0.0; 3],
            1.0,
            bevy::prelude::AlphaMode::Blend,
            false,
        );
        for (cloud, noise) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            material.parameters.terrain_noise.z = cloud;
            material.parameters.terrain_noise.w = noise;
            assert!(road_override(&image, &material).is_none());
        }
        material.parameters.terrain_noise.z = 1.0;
        material.parameters.terrain_noise.w = 1.0;
        let descriptor = road_override(&image, &material).unwrap();
        assert_eq!(
            descriptor.mipmap_filter,
            if trilinear {
                ImageFilterMode::Linear
            } else {
                ImageFilterMode::Nearest
            }
        );
        assert_eq!(descriptor.lod_max_clamp.to_bits(), 2.0_f32.to_bits());
        assert_eq!(descriptor.min_filter, ImageFilterMode::Linear);
    }
}

#[test]
fn deferred_road_texture_apply_differs_from_direct_terrain_noise_state() {
    let image = Image {
        sampler: super::super::terrain_filter::noise(),
        ..Default::default()
    };
    let ImageSampler::Descriptor(terrain) = &image.sampler else {
        panic!("explicit native terrain sampler");
    };
    assert_eq!(terrain.min_filter, ImageFilterMode::Nearest);
    assert_eq!(terrain.mag_filter, ImageFilterMode::Linear);
    assert_eq!(terrain.mipmap_filter, ImageFilterMode::Nearest);
    assert_eq!(terrain.lod_max_clamp.to_bits(), 0.0_f32.to_bits());
    // RoadShader's deferred TextureClass::Apply follows its explicit stage
    // writes; native default Bilinear restores linear spatial/point mip.
    let road = road_noise_sampler(&image, Settings::default(), false);
    assert_eq!(road.min_filter, ImageFilterMode::Linear);
    assert_eq!(road.mag_filter, ImageFilterMode::Linear);
    assert_eq!(road.mipmap_filter, ImageFilterMode::Nearest);
    assert!(road.lod_max_clamp > 0.0);
    let disabled = road_noise_sampler(&image, Settings::parse(Some("None"), 2), false);
    assert_eq!(disabled.lod_max_clamp.to_bits(), 0.0_f32.to_bits());
    let anisotropic = road_noise_sampler(&image, Settings::parse(Some("Anisotropic"), 16), false);
    assert_eq!(anisotropic.anisotropy_clamp, 1);
    assert_eq!(anisotropic.mipmap_filter, ImageFilterMode::Linear);
    for mode in ["Trilinear", "Anisotropic"] {
        let cloud = road_noise_sampler(&image, Settings::parse(Some(mode), 16), true);
        assert_eq!(cloud.min_filter, ImageFilterMode::Linear);
        assert_eq!(cloud.mipmap_filter, ImageFilterMode::Nearest);
        assert_eq!(cloud.anisotropy_clamp, 1);
    }
    assert_eq!(image.sampler, ImageSampler::Descriptor(terrain.clone()));
}

#[test]
fn extra_terrain_blend_uses_road_base_filters_in_each_noise_mode() {
    for trilinear in [false, true] {
        let image = Image {
            sampler: ImageSampler::Descriptor(super::super::terrain_filter::surface(
                false, trilinear,
            )),
            ..Default::default()
        };
        let mut material = SourceMaterial::new(
            [1.0; 3],
            [1.0; 3],
            [0.0; 3],
            1.0,
            bevy::prelude::AlphaMode::Blend,
            false,
        );
        for (cloud, macro_enabled) in [(false, false), (true, false), (false, true), (true, true)] {
            material.parameters.terrain_noise.z = f32::from(cloud);
            material.parameters.terrain_noise.w = f32::from(macro_enabled);
            let sampler = extra_blend_sampler(&image, &material, Settings::default()).unwrap();
            // TextureClass::Apply uses the ordinary preference even when the
            // terrain flags requested point spatial filtering. Only dual noise
            // replaces its mip selection with the terrain trilinear flag.
            assert_eq!(sampler.min_filter, ImageFilterMode::Linear);
            assert_eq!(sampler.mag_filter, ImageFilterMode::Linear);
            assert_eq!(
                sampler.mipmap_filter,
                if trilinear && cloud && macro_enabled {
                    ImageFilterMode::Linear
                } else {
                    ImageFilterMode::Nearest
                }
            );
        }
    }
}
