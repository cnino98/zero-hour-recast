//! `TextureFilterClass::_Init_Filters` and `OptionPreferences` texture overrides.
use super::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use crate::render::source_material::SourceMaterial;
use bevy::prelude::Image;
mod update;
pub use update::register;

const DEFAULT_FILTER: &str = "WW3D default texture filter";
const ROAD_LINEAR: &str = "W3D road linear mip filter";
const ROAD_POINT: &str = "W3D road point mip filter";
const WATER_FILTER: &str = "W3D water linear spatial filter";
pub(super) const TERRAIN_FILTER: &str = "W3D terrain texture filter";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    None,
    Point,
    Bilinear,
    Trilinear,
    Anisotropic,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    mode: Mode,
    anisotropy: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Bilinear,
            anisotropy: 2,
        }
    }
}

impl Settings {
    pub fn parse(mode: Option<&str>, anisotropy: i32) -> Self {
        let mode = mode.map_or(Mode::Bilinear, |value| {
            [
                Mode::None,
                Mode::Point,
                Mode::Bilinear,
                Mode::Trilinear,
                Mode::Anisotropic,
            ]
            .into_iter()
            .zip(["None", "Point", "Bilinear", "Trilinear", "Anisotropic"])
            .find_map(|(mode, name)| value.eq_ignore_ascii_case(name).then_some(mode))
            .unwrap_or(Mode::None)
        });
        // OptionPreferences clamps atoi to 2..16, then keeps the highest bit.
        let value = u16::try_from(anisotropy.clamp(2, 16)).expect("native anisotropy range");
        Self {
            mode,
            anisotropy: 1 << value.ilog2(),
        }
    }

    fn apply(self, sampler: &mut ImageSamplerDescriptor, stage: u8) {
        let spatial = if matches!(self.mode, Mode::None | Mode::Point) {
            ImageFilterMode::Nearest
        } else {
            ImageFilterMode::Linear
        };
        sampler.min_filter = spatial;
        sampler.mag_filter = spatial;
        sampler.mipmap_filter = if matches!(self.mode, Mode::Trilinear | Mode::Anisotropic) {
            ImageFilterMode::Linear
        } else {
            ImageFilterMode::Nearest
        };
        sampler.anisotropy_clamp = if self.mode == Mode::Anisotropic && stage == 0 {
            self.anisotropy
        } else {
            1
        };
        if self.mode == Mode::None {
            sampler.lod_min_clamp = 0.0;
            sampler.lod_max_clamp = 0.0;
        }
    }
}

pub fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        label: Some(DEFAULT_FILTER.into()),
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        min_filter: ImageFilterMode::Linear,
        mag_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Nearest,
        ..Default::default()
    }
}

pub fn road_sampler(terrain: &ImageSamplerDescriptor) -> ImageSamplerDescriptor {
    let mut descriptor = sampler();
    descriptor.label = Some(
        if terrain.mipmap_filter == ImageFilterMode::Linear {
            ROAD_LINEAR
        } else {
            ROAD_POINT
        }
        .into(),
    );
    descriptor.lod_max_clamp = 2.0; // RoadType requests MIP_LEVELS_3.
    descriptor
}

pub fn water_sampler() -> ImageSampler {
    let mut descriptor = sampler();
    descriptor.label = Some(WATER_FILTER.into());
    ImageSampler::Descriptor(descriptor)
}

fn road_override(image: &Image, material: &SourceMaterial) -> Option<ImageSamplerDescriptor> {
    if material.parameters.terrain_noise.z == 0.0 || material.parameters.terrain_noise.w == 0.0 {
        return None; // RoadShader2Stage leaves its base texture's filter intact.
    }
    let ImageSampler::Descriptor(original) = &image.sampler else {
        return None;
    };
    let mip = match original.label.as_deref() {
        Some(ROAD_LINEAR) => ImageFilterMode::Linear,
        Some(ROAD_POINT) => ImageFilterMode::Nearest,
        _ => return None,
    };
    let mut sampler = original.clone();
    // RoadShaderPixelShader::set overrides base MIPFILTER in dual-noise mode.
    // WebGPU forbids anisotropy with nearest mip; retain its anisotropic path
    // with linear mip for that documented custom-data/backend combination.
    sampler.mipmap_filter = if sampler.anisotropy_clamp > 1 {
        ImageFilterMode::Linear
    } else {
        mip
    };
    sampler.lod_max_clamp = 2.0;
    Some(sampler)
}

fn road_noise_sampler(image: &Image, settings: Settings, cloud: bool) -> ImageSamplerDescriptor {
    let mut descriptor = match &image.sampler {
        ImageSampler::Descriptor(descriptor) => descriptor.clone(),
        ImageSampler::Default => sampler(),
    };
    // RoadShader queues Set_Texture(1/2) after its initial Apply. Draw then
    // applies TextureClass::Filter, superseding the earlier explicit stage writes.
    // Its mip selection also supersedes the direct terrain stage's NONE cap.
    descriptor.lod_max_clamp = ImageSamplerDescriptor::default().lod_max_clamp;
    settings.apply(&mut descriptor, 1);
    // CloudMapTerrainTextureClass sets FILTER_TYPE_FAST for mip mapping;
    // LightMapTerrainTextureClass retains DEFAULT/BEST. FAST is point mip
    // even with Trilinear/Anisotropic; None still clamps to the base level.
    if cloud {
        descriptor.mipmap_filter = ImageFilterMode::Nearest;
    }
    descriptor
}

fn terrain_blend_sampler(image: &Image) -> Option<ImageSamplerDescriptor> {
    let ImageSampler::Descriptor(original) = &image.sampler else {
        return None;
    };
    if original.label.as_deref() != Some(TERRAIN_FILTER)
        || original.mipmap_filter == ImageFilterMode::Linear
    {
        return None;
    }
    // HeightMap's second atlas stage becomes a separate alpha-blended draw in
    // this renderer; preserve the native pixel-shader stage-one mip selector.
    let mut sampler = original.clone();
    sampler.mipmap_filter = ImageFilterMode::Linear;
    Some(sampler)
}

fn extra_blend_sampler(
    image: &Image,
    material: &SourceMaterial,
    settings: Settings,
) -> Option<ImageSamplerDescriptor> {
    let ImageSampler::Descriptor(original) = &image.sampler else {
        return None;
    };
    if original.label.as_deref() != Some(TERRAIN_FILTER) {
        return None;
    }
    // HeightMap's extra atlas is RoadShader stage0, not TerrainShader stage1.
    // One/no-noise paths keep TextureClass::Apply; dual noise overrides only mip.
    let mut sampler = original.clone();
    settings.apply(&mut sampler, 0);
    if material.parameters.terrain_noise.z != 0.0 && material.parameters.terrain_noise.w != 0.0 {
        sampler.mipmap_filter = if sampler.anisotropy_clamp > 1 {
            ImageFilterMode::Linear
        } else {
            original.mipmap_filter
        };
        sampler.lod_max_clamp = 2.0;
    }
    Some(sampler)
}

fn detail_sampler(image: &Image, settings: Settings) -> Option<ImageSamplerDescriptor> {
    let ImageSampler::Descriptor(original) = &image.sampler else {
        return None;
    };
    let mut sampler = original.clone();
    match original.label.as_deref() {
        Some(DEFAULT_FILTER) if settings.mode == Mode::Anisotropic => {
            settings.apply(&mut sampler, 1);
        }
        _ => return None,
    }
    Some(sampler)
}

#[cfg(test)]
mod tests;
