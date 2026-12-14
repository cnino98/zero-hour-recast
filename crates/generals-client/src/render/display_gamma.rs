//! Apply the DX8 gamma ramp to the completed fullscreen game image.
use crate::settings::options_preferences::Preferences;
use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    core_pipeline::{FullscreenShader, schedule::Core2d, upscaling::upscaling},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, FragmentState, Operations,
            PipelineCache, RenderPassColorAttachment, RenderPassDescriptor,
            RenderPipelineDescriptor, ShaderStages, ShaderType, TextureFormat, TextureSampleType,
            binding_types::{texture_2d, uniform_buffer},
        },
        renderer::{RenderContext, ViewQuery},
        view::ViewTarget,
    },
    ui_render::render_pass::ui_pass,
    window::{PrimaryWindow, WindowMode},
};

pub struct Plugin;
impl bevy::app::Plugin for Plugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "display_gamma/ramp.wgsl");
        app.add_plugins((
            ExtractComponentPlugin::<Gamma>::default(),
            UniformComponentPlugin::<Gamma>::default(),
        ))
        .add_systems(Update, update);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(RenderStartup, prepare);
            render.add_systems(Core2d, draw.after(ui_pass).before(upscaling));
        }
    }
}

#[derive(Component, Clone, Copy, ExtractComponent, ShaderType, PartialEq)]
struct Gamma {
    inverse: f32,
}

fn inverse_gamma(position: i32) -> f32 {
    let pos = f32::from(u16::try_from(position.clamp(0, 100)).expect("bounded gamma slider"));
    (if pos < 50. {
        1. - 0.4 * (50. - pos) / 50.
    } else {
        1. + (pos - 50.) / 50.
    })
    .recip()
}

fn update(
    mut commands: Commands,
    prefs: Option<Res<Preferences>>,
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(Entity, Option<&Gamma>), With<IsDefaultUiCamera>>,
) {
    let (Ok(window), Some(prefs)) = (window.single(), prefs) else {
        return;
    };
    let value = prefs.gamma();
    for (entity, old) in &camera {
        if matches!(window.mode, WindowMode::Windowed) || value == 50 && old.is_none() {
            if old.is_some() {
                commands.entity(entity).remove::<Gamma>();
            }
        } else {
            let gamma = Gamma {
                inverse: inverse_gamma(value),
            };
            if old != Some(&gamma) {
                commands.entity(entity).insert(gamma);
            }
        }
    }
}

#[derive(Resource)]
struct Ramp {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
}

fn prepare(
    mut commands: Commands,
    assets: Res<AssetServer>,
    shader: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let (assets, shader, cache) = (assets.into_inner(), shader.into_inner(), cache.into_inner());
    let layout = BindGroupLayoutDescriptor::new(
        "display_gamma",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<Gamma>(true),
            ),
        ),
    );
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("Fullscreen display gamma".into()),
        layout: vec![layout.clone()],
        vertex: shader.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: load_embedded_asset!(assets, "display_gamma/ramp.wgsl"),
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(Ramp { layout, pipeline });
}

fn draw(
    // Bevy retains the uniform index after removing the extracted setting.
    // Only a camera with a live ramp may write into the composed frame.
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<Gamma>), With<Gamma>>,
    ramp: Option<Res<Ramp>>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<Gamma>>,
    mut ctx: RenderContext,
) {
    let (target, index) = view.into_inner();
    let (cache, uniforms) = (cache.into_inner(), uniforms.into_inner());
    // SourceUi uses an unorm attachment containing sRGB component values.
    if target.main_texture_format() != TextureFormat::Rgba8Unorm {
        return;
    }
    let Some(ramp) = ramp else {
        return;
    };
    let (Some(pipeline), Some(binding)) = (
        cache.get_render_pipeline(ramp.pipeline),
        uniforms.uniforms().binding(),
    ) else {
        return;
    };
    let output = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "display_gamma",
        &cache.get_bind_group_layout(&ramp.layout),
        &BindGroupEntries::sequential((output.source, binding)),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("Fullscreen display gamma"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: output.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[index.index()]);
    pass.draw(0..3, 0..1);
}
