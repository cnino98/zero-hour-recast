//! SH 2bfaea60 `RTS3DScene::flushOccludedObjectsIntoStencil`.
use bevy::{
    asset::embedded_asset,
    prelude::*,
    render::extract_component::{ExtractComponent, ExtractComponentPlugin},
};
use generals_assets::{content, virtual_assets::VirtualAssets};
use std::{error::Error, sync::Arc};
#[cfg(all(test, local_validation))]
mod gpu_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/occlusion/gpu_tests.rs"
    ));
}
mod render;
mod roster;
pub use render::Stencil;

#[derive(Component, Clone, ExtractComponent)]
pub struct OcclusionPreparePass;
#[derive(Component, Clone, ExtractComponent)]
pub struct OcclusionResolvePass;
pub struct OcclusionPlugin;
impl Plugin for OcclusionPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "occlusion.wgsl");
        app.add_plugins((
            ExtractComponentPlugin::<OcclusionPreparePass>::default(),
            ExtractComponentPlugin::<OcclusionResolvePass>::default(),
        ))
        .init_resource::<Frame>()
        .add_systems(
            PostUpdate,
            roster::update
                .after(crate::models::model_shadows::update)
                .after(crate::models::model_render::update_rigid_meshes)
                .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
                .run_if(resource_exists::<Settings>)
                .run_if(resource_exists::<crate::playtest::Match>),
        );
        render::register(app);
    }
}
#[derive(Resource)]
pub struct Settings {
    enabled: bool,
    luminance: f32,
    delay: u32,
    translucent_limit: usize,
}
pub fn load(assets: &VirtualAssets) -> Result<Settings, Box<dyn Error>> {
    let file = content::scan(assets.read("data/ini/gamedata.ini")?)?;
    let lines = &file
        .declarations
        .iter()
        .find(|item| item.kind == "GameData")
        .ok_or("GameData missing")?
        .lines;
    let field = |name| {
        crate::skirmish_data::field(lines, 0, name)
            .ok_or_else(|| format!("GameData {name} missing"))
    };
    Ok(Settings {
        enabled: crate::skirmish_data::scalar(field("UseBehindBuildingMarker")?)?
            .eq_ignore_ascii_case("Yes"),
        luminance: crate::skirmish_data::scalar(field("OccludedColorLuminanceScale")?)?.parse()?,
        delay: crate::skirmish_data::source_numbers::duration_frames(
            crate::skirmish_data::scalar(field("DefaultOcclusionDelay")?)?,
        )?,
        translucent_limit: crate::skirmish_data::field(lines, 0, "MaxTranslucentObjects")
            .map(crate::skirmish_data::scalar)
            .transpose()?
            .map(str::parse)
            .transpose()?
            .unwrap_or(512),
    })
}
#[derive(Clone)]
struct Paint {
    vertices: Vec<[f32; 9]>,
    texture: Option<Handle<Image>>,
    detail: Option<Handle<Image>>,
    alpha_test: f32,
    detail_alpha: u32,
    depth_write: bool,
    depth_compare: Option<bevy::render::render_resource::CompareFunction>,
    double_sided: bool,
    reference: u32,
    kind: Kind,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Prelude,
    Plain,
    Occludee,
    Translucent,
    Occluder,
}
#[derive(Resource, Default, Clone)]
struct Frame {
    paints: Arc<Vec<Paint>>,
    colors: Vec<(u32, [f32; 4])>,
    mask: u32,
    collapse: bool,
}

// Native reverses four player-index bits so the first seven colors leave four
// counter bits available to overlapping shadow volumes.
const fn player_bits(index: u32) -> u32 {
    (index & 15).reverse_bits() >> 25
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_player_indices_reserve_shadow_counter_bits() {
        assert_eq!(
            (1..=8).map(super::player_bits).collect::<Vec<_>>(),
            [64, 32, 96, 16, 80, 48, 112, 8]
        );
    }
}

#[cfg(all(test, local_validation))]
mod transition_tests {
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/occlusion/transition_tests.rs"
    ));
}
