//! `StaticGameLODInfo` defaults, installed presets, and per-option Custom overrides.
pub mod msaa;
use crate::{
    settings::options_preferences::Preferences,
    skirmish_data::{field, scalar},
};
use bevy::prelude::*;
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::error::Error;

const NAMES: [&str; 5] = ["Low", "Medium", "High", "VeryHigh", "Custom"];
const OPTIONS: [&str; 10] = [
    "UseShadowVolumes",
    "UseShadowDecals",
    "UseCloudMap",
    "UseLightMap",
    "ShowSoftWaterEdge",
    "ExtraAnimations",
    "DynamicLOD",
    "HeatEffects",
    "BuildingOcclusion",
    "ShowTrees",
];
const INI_FIELDS: [&str; 10] = [
    "UseShadowVolumes",
    "UseShadowDecals",
    "UseCloudMap",
    "UseLightMap",
    "ShowSoftWaterEdge",
    "UseBuildupScaffolds",
    "EnableDynamicLOD",
    "UseHeatEffects",
    "UseBehindBuildingMarker",
    "UseTrees",
];

#[derive(Clone, PartialEq, Eq, Resource)]
pub struct GameLod {
    pub(crate) switches: [bool; 10],
    pub(crate) level: usize,
    pub(crate) max_particles: usize,
    pub(crate) texture_reduction: u8,
    pub(crate) fps_limit: bool,
    pub(crate) tree_sway: bool,
    pub(crate) track_edges: usize,
    pub(crate) track_opaque_edges: usize,
    pub(crate) track_fade_ms: u32,
}

#[derive(Resource)]
pub struct Presets([GameLod; 5]);

impl Presets {
    pub(crate) fn load(assets: &VirtualAssets) -> Result<Self, Box<dyn Error>> {
        Self::load_for_memory(assets, crate::content::world_data::preset_trees()?)
    }

    fn load_for_memory(
        assets: &VirtualAssets,
        memory_passed: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let globals = content::scan(assets.read("data/ini/gamedata.ini")?)?;
        let game = globals
            .declarations
            .iter()
            .find(|item| item.kind == "GameData")
            .ok_or("Missing GameData")?;
        let levels = content::scan(assets.read("data/ini/gamelod.ini")?)?;
        let mut presets = std::array::from_fn(|index| GameLod {
            switches: [true; 10],
            level: index,
            max_particles: if index == 3 { 5000 } else { 2500 },
            texture_reduction: 0,
            fps_limit: true,
            tree_sway: true,
            track_edges: 100,
            track_opaque_edges: 25,
            // GameLODManager::initStaticLODLevels initializes VeryHigh without INI data.
            track_fade_ms: if index == 3 { 60_000 } else { 300_000 },
        });
        for (i, preset) in presets.iter_mut().enumerate() {
            if let Some(line) = field(&game.lines, 0, "UseBehindBuildingMarker") {
                preset.switches[8] = scalar(line)?.eq_ignore_ascii_case("yes");
            }
            let lines = if i == 4 {
                &game.lines
            } else if let Some(level) = levels.declarations.iter().find(|item| {
                item.kind == "StaticGameLOD" && item.name.eq_ignore_ascii_case(NAMES[i])
            }) {
                &level.lines
            } else {
                continue;
            };
            for (index, key) in INI_FIELDS.iter().enumerate() {
                if let Some(line) = field(lines, 0, key) {
                    preset.switches[index] = scalar(line)?.eq_ignore_ascii_case("yes");
                }
            }
            if let Some(line) = field(lines, 0, "MaxParticleCount") {
                preset.max_particles = scalar(line)?.parse()?;
            }
            if let Some(line) = field(lines, 0, "TextureReductionFactor") {
                preset.texture_reduction = scalar(line)?.parse::<i32>()?.clamp(0, 2).try_into()?;
            }
            if let Some(line) = field(lines, 0, "UseTreeSway") {
                preset.tree_sway = scalar(line)?.eq_ignore_ascii_case("yes");
            }
            if let Some(line) = field(lines, 0, "MaxTankTrackEdges") {
                preset.track_edges = scalar(line)?.parse()?;
            }
            if let Some(line) = field(lines, 0, "MaxTankTrackOpaqueEdges") {
                preset.track_opaque_edges = scalar(line)?.parse()?;
            }
            if let Some(line) = field(lines, 0, "MaxTankTrackFadeDelay") {
                preset.track_fade_ms = scalar(line)?.parse()?;
            }
            if let Some(line) = field(lines, 0, "UseFPSLimit") {
                preset.fps_limit = scalar(line)?.eq_ignore_ascii_case("yes");
            }
        }
        // getRecommendedTextureLODLevel forces Low when the native memory test fails.
        let low_texture = presets[0].texture_reduction;
        for preset in &mut presets[..4] {
            preset.switches[9] = memory_passed;
            if !memory_passed {
                preset.texture_reduction = low_texture;
            }
        }
        Ok(Self(presets))
    }

    pub(crate) fn current(&self, prefs: &Preferences, previous: Option<&GameLod>) -> GameLod {
        let level = prefs
            .field("StaticGameLOD")
            .or_else(|| prefs.field("IdealStaticGameLOD"))
            .and_then(|name| {
                NAMES
                    .iter()
                    .position(|level| level.eq_ignore_ascii_case(name))
            })
            .unwrap_or(2);
        let mut value = self.0[level].clone();
        if level == 4 {
            // refreshCustomStaticLODLevel copies running GlobalData, including tracks.
            if let Some(previous) = previous {
                value.track_edges = previous.track_edges;
                value.track_opaque_edges = previous.track_opaque_edges;
                value.track_fade_ms = previous.track_fade_ms;
            }
            for (index, key) in OPTIONS.iter().enumerate() {
                if let Some(option) = prefs.field(key) {
                    value.switches[index] = option.eq_ignore_ascii_case("yes");
                }
            }
            if let Some(number) = prefs.field("MaxParticleCount") {
                value.max_particles =
                    usize::try_from(number.parse::<i32>().unwrap_or_default().max(100))
                        .expect("nonnegative particle cap");
            }
            if let Some(number) = prefs.field("TextureReduction") {
                value.texture_reduction =
                    u8::try_from(number.parse::<i32>().unwrap_or_default().clamp(0, 2))
                        .expect("bounded texture reduction");
            }
            value.tree_sway = value.switches[5];
            value.fps_limit = prefs.render_limit_enabled(value.fps_limit);
        }
        value
    }
}

pub fn update(prefs: Res<Preferences>, presets: Res<Presets>, mut current: ResMut<GameLod>) {
    if prefs.is_changed() || presets.is_changed() {
        let next = presets
            .into_inner()
            .current(prefs.into_inner(), Some(&current));
        // Native setStaticLODLevel reapplies Custom even when its values compare equal.
        if next.level == 4 {
            *current = next;
        } else {
            current.set_if_neq(next);
        }
    }
}

#[cfg(all(test, local_validation))]
mod installed {
    use super::*;
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/graphics_presets.rs"
    ));
}
