//! Apply source sampler choices before Bevy extracts images and material bindings.
use super::{
    DEFAULT_FILTER, Mode, ROAD_LINEAR, ROAD_POINT, Settings, TERRAIN_FILTER, WATER_FILTER,
    detail_sampler, extra_blend_sampler, road_noise_sampler, road_override, terrain_blend_sampler,
};
use crate::{
    render::source_material::SourceMaterial, settings::options_preferences::Preferences,
    world::tree_material::TreeMaterial,
};
use bevy::{
    asset::AssetEventSystems,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};
use std::collections::{HashMap, HashSet};

#[derive(Default, Resource)]
struct Filters {
    original: HashMap<AssetId<Image>, ImageSamplerDescriptor>,
    applied: Option<Settings>,
    warned_anisotropic_road: bool,
}

pub fn register(app: &mut App) {
    app.init_resource::<Filters>()
        .add_systems(PostUpdate, update.before(AssetEventSystems));
}

fn update(
    preferences: Option<Res<Preferences>>,
    mut filters: ResMut<Filters>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SourceMaterial>>,
    trees: Option<ResMut<Assets<TreeMaterial>>>,
) {
    let settings = preferences
        .map(Res::into_inner)
        .map_or_else(Settings::default, Preferences::texture_filter);
    if filters.applied == Some(settings) && !images.is_changed() && !materials.is_changed() {
        return;
    }
    let changed = update_images(&mut filters, &mut images, settings);
    let updates: Vec<_> = materials
        .iter()
        .filter_map(|(id, material)| {
            let detail = material
                .detail_texture
                .as_ref()
                .and_then(|handle| images.get(handle));
            let override_sampler = detail.and_then(|image| detail_sampler(image, settings));
            let primary = material
                .texture
                .as_ref()
                .and_then(|handle| images.get(handle));
            let blend_sampler = primary
                .filter(|_| {
                    matches!(material.alpha_mode, AlphaMode::Blend)
                        && (1.0..2.0).contains(&material.depth_bias)
                })
                .and_then(terrain_blend_sampler)
                .or_else(|| {
                    primary
                        .filter(|_| matches!(material.alpha_mode, AlphaMode::Blend) && material.depth_bias >= 2.0)
                        .and_then(|image| extra_blend_sampler(image, material, settings))
                })
                .or_else(|| primary.and_then(|image| road_override(image, material)));
            let texture_changed = material
                .texture
                .iter()
                .chain(&material.detail_texture)
                .any(|handle| changed.contains(&handle.id()));
            // HeightMap::renderExtraBlendTiles uses the road shader. The second
            // alpha terrain layer is the extra blend; primary layer1 retains
            // the ordinary terrain pixel shader's direct noise stages.
            let road = primary.is_some_and(|image| matches!(&image.sampler,
                ImageSampler::Descriptor(sampler) if matches!(sampler.label.as_deref(), Some(ROAD_LINEAR | ROAD_POINT))
                    || (sampler.label.as_deref() == Some(TERRAIN_FILTER)
                        && matches!(material.alpha_mode, AlphaMode::Blend)
                        && material.depth_bias >= 2.0)));
            let noise: [_; 2] = std::array::from_fn(|stage| {
                road.then_some(&material.noise[stage])
                    .and_then(Option::as_ref)
                    .and_then(|handle| images.get(handle))
                    .map(|image| road_noise_sampler(image, settings, stage == 0))
            });
            let samplers = [blend_sampler, override_sampler, noise[0].clone(), noise[1].clone()];
            (material.sampler_overrides != samplers || texture_changed).then_some((id, samplers))
        }).collect();
    for (id, samplers) in updates {
        materials
            .get_mut(id)
            .expect("registered source material")
            .sampler_overrides = samplers;
    }
    if let Some(mut trees) = trees {
        let updates: Vec<_> = trees
            .iter()
            .filter_map(|(id, material)| changed.contains(&material.atlas.id()).then_some(id))
            .collect();
        for id in updates {
            trees
                .get_mut(id)
                .expect("registered tree material")
                .into_inner();
        }
    }
    filters.applied = Some(settings);
}

fn update_images(
    filters: &mut Filters,
    images: &mut Assets<Image>,
    settings: Settings,
) -> HashSet<AssetId<Image>> {
    if settings.mode == Mode::Anisotropic
        && !filters.warned_anisotropic_road
        && images.iter().any(|(_, image)| {
            matches!(&image.sampler,
            ImageSampler::Descriptor(sampler) if sampler.label.as_deref() == Some(ROAD_POINT))
        })
    {
        warn!(
            "TextureFilter=Anisotropic with TrilinearTerrainTex=No: WebGPU requires linear mip filtering for anisotropic road sampling"
        );
        filters.warned_anisotropic_road = true;
    }
    let mut changed = HashSet::new();
    let candidates: Vec<_> = images
        .iter()
        .filter_map(|(id, image)| {
            let ImageSampler::Descriptor(descriptor) = &image.sampler else {
                return None;
            };
            matches!(
                descriptor.label.as_deref(),
                Some(DEFAULT_FILTER | WATER_FILTER | ROAD_LINEAR | ROAD_POINT)
            )
            .then_some((id, descriptor.clone()))
        })
        .collect();
    filters.original.retain(|id, _| images.contains(*id));
    for (id, current) in candidates {
        let original = filters
            .original
            .entry(id)
            .or_insert_with(|| current.clone());
        let mut desired = original.clone();
        // Address and source LOD caps belong to the texture, not the preference.
        desired.address_mode_u = current.address_mode_u;
        desired.address_mode_v = current.address_mode_v;
        settings.apply(&mut desired, 0);
        // setupJbaWaterShader/setupRiverWaterShader explicitly select linear
        // spatial filtering after applying the texture's ordinary mip setting.
        if desired.label.as_deref() == Some(WATER_FILTER) {
            desired.min_filter = ImageFilterMode::Linear;
            desired.mag_filter = ImageFilterMode::Linear;
            desired.anisotropy_clamp = 1;
        }
        if desired != current {
            images.get_mut(id).expect("registered image").sampler =
                ImageSampler::Descriptor(desired);
            changed.insert(id);
        }
    }
    changed
}
