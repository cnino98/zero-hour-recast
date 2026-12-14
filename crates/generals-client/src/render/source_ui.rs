//! Native UI blends encoded texture and vertex colors directly into the world frame.
use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    camera::{CameraOutputMode, CompositingSpace},
    prelude::*,
    render::{RenderApp, RenderStartup, render_resource::BlendState},
    ui_render::{
        UiPipeline, init_ui_pipeline,
        ui_texture_slice_pipeline::{UiTextureSlicePipeline, init_ui_texture_slice_pipeline},
    },
};

pub struct SourceUiPlugin;

impl Plugin for SourceUiPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "source_ui.wgsl");
        embedded_asset!(app, "source_ui_tiled.wgsl");
        app.add_systems(PostUpdate, clear_color);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(
                RenderStartup,
                shaders
                    .after(init_ui_pipeline)
                    .after(init_ui_texture_slice_pipeline),
            );
        }
    }
}

fn shaders(
    assets: Res<AssetServer>,
    mut plain: ResMut<UiPipeline>,
    mut tiled: ResMut<UiTextureSlicePipeline>,
) {
    let assets = assets.into_inner();
    plain.shader = load_embedded_asset!(assets, "source_ui.wgsl");
    tiled.shader = load_embedded_asset!(assets, "source_ui_tiled.wgsl");
}

/// UI texels must be filtered in their original encoded channel space.
/// Reinterpret compatible storage only; retain source bytes, mips and sampler.
pub fn encoded_image(mut image: Image) -> Image {
    image.texture_descriptor.format = image.texture_descriptor.format.remove_srgb_suffix();
    if let Some(view) = &mut image.texture_view_descriptor {
        view.format = view.format.map(|format| format.remove_srgb_suffix());
    }
    image
}

pub fn camera(clear_color: ClearColorConfig) -> impl Bundle {
    (
        Camera2d,
        Msaa::Off,
        bevy::ui_render::UiAntiAlias::Off,
        CompositingSpace::Srgb,
        Camera {
            order: 100,
            clear_color,
            // Preserve the shared world texture above. The window is a separate
            // attachment. Initialize its first use even when Bevy's Metal
            // upscaling pass cannot draw yet. Later passes retain prior writes.
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::REPLACE),
                clear_color: ClearColorConfig::Custom(Color::BLACK),
            },
            ..default()
        },
        IsDefaultUiCamera,
    )
}

fn clear_color(
    world: Query<
        &Camera,
        (
            With<crate::playtest_view::WorldCamera>,
            Without<IsDefaultUiCamera>,
        ),
    >,
    mut ui: Query<&mut Camera, With<IsDefaultUiCamera>>,
) {
    let world_active = world.iter().any(|camera| camera.is_active);
    for mut camera in &mut ui {
        let correct = match camera.clear_color {
            ClearColorConfig::None => world_active,
            ClearColorConfig::Custom(color) => !world_active && color == Color::BLACK,
            ClearColorConfig::Default => false,
        };
        if !correct {
            camera.clear_color = if world_active {
                ClearColorConfig::None
            } else {
                ClearColorConfig::Custom(Color::BLACK)
            };
        }
    }
}

#[cfg(test)]
mod tests;
