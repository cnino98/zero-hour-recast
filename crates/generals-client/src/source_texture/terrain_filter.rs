//! `TerrainShader2Stage::set` overrides the general WW3D texture filter setting.
use super::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::error::Error;

pub fn load(assets: &VirtualAssets) -> Result<ImageSamplerDescriptor, Box<dyn Error>> {
    let files = [content::scan(assets.read("data/ini/gamedata.ini")?)?];
    let lines = &crate::skirmish_data::definition(&files, "GameData", "")?.lines;
    let enabled = |name| -> Result<bool, Box<dyn Error>> {
        match crate::skirmish_data::field(lines, 0, name)
            .map(crate::skirmish_data::scalar)
            .transpose()?
        {
            Some("Yes" | "YES") => Ok(true),
            Some("No" | "NO") | None => Ok(false),
            _ => Err("invalid terrain texture filtering flag".into()),
        }
    };
    Ok(surface(
        enabled("BilinearTerrainTex")?,
        enabled("TrilinearTerrainTex")?,
    ))
}

pub(super) fn surface(bilinear: bool, trilinear: bool) -> ImageSamplerDescriptor {
    let spatial = if bilinear || trilinear {
        ImageFilterMode::Linear
    } else {
        ImageFilterMode::Nearest
    };
    ImageSamplerDescriptor {
        label: Some(super::filtering::TERRAIN_FILTER.into()),
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        min_filter: spatial,
        mag_filter: spatial,
        mipmap_filter: if trilinear {
            ImageFilterMode::Linear
        } else {
            ImageFilterMode::Nearest
        },
        ..Default::default()
    }
}

pub fn cloud() -> ImageSampler {
    let mut sampler = surface(true, true);
    sampler.label = None;
    // CloudMapTerrainTextureClass uses FAST mip filtering. The live native
    // dual-noise terrain stage retains POINT mip, with linear spatial filtering.
    sampler.mipmap_filter = ImageFilterMode::Nearest;
    ImageSampler::Descriptor(sampler)
}

/// The native stage-three noise uses point minification with mip filtering disabled.
pub fn noise() -> ImageSampler {
    let mut sampler = surface(true, true);
    sampler.label = None;
    sampler.min_filter = ImageFilterMode::Nearest;
    // TerrainShaderPixelShader sets MIN/MAG on stage3 but never MIPFILTER.
    // Direct SetTexture bypasses TextureClass::Apply, retaining D3D's NONE
    // default. Allocated texture mips must not make this stage sample them.
    sampler.mipmap_filter = ImageFilterMode::Nearest;
    sampler.lod_max_clamp = 0.0;
    ImageSampler::Descriptor(sampler)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_flags_and_noise_preserve_distinct_native_filter_operations() {
        for (bilinear, trilinear, spatial, mip) in [
            (
                false,
                false,
                ImageFilterMode::Nearest,
                ImageFilterMode::Nearest,
            ),
            (
                true,
                false,
                ImageFilterMode::Linear,
                ImageFilterMode::Nearest,
            ),
            (
                false,
                true,
                ImageFilterMode::Linear,
                ImageFilterMode::Linear,
            ),
            (true, true, ImageFilterMode::Linear, ImageFilterMode::Linear),
        ] {
            let sampler = surface(bilinear, trilinear);
            assert_eq!(sampler.min_filter, spatial);
            assert_eq!(sampler.mag_filter, spatial);
            assert_eq!(sampler.mipmap_filter, mip);
        }
        let ImageSampler::Descriptor(noise) = noise() else {
            unreachable!()
        };
        assert_eq!(noise.min_filter, ImageFilterMode::Nearest);
        assert_eq!(noise.mag_filter, ImageFilterMode::Linear);
        assert_eq!(noise.mipmap_filter, ImageFilterMode::Nearest);
        assert_eq!(noise.lod_max_clamp.to_bits(), 0.0_f32.to_bits());
        let ImageSampler::Descriptor(cloud) = cloud() else {
            unreachable!()
        };
        assert_eq!(cloud.mipmap_filter, ImageFilterMode::Nearest);
        assert!(cloud.lod_max_clamp > 0.0);
    }
}
