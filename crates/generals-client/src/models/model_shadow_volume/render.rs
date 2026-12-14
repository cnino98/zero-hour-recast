//! Dedicated Z-pass stencil attachment, then native framebuffer multiplication.

use super::{Frame, ShadowVolumePass};
use bevy::{
    core_pipeline::{Core3dSystems, schedule::Core3d},
    mesh::VertexBufferLayout,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntry,
            BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState,
            BufferBindingType, BufferInitDescriptor, BufferSize, BufferUsages,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, CompareFunction, DepthBiasState,
            DepthStencilState, Face, FragmentState, LoadOp, Operations, PipelineCache,
            RenderPassDepthStencilAttachment, RenderPassDescriptor, RenderPipeline,
            RenderPipelineDescriptor, ShaderStages, StencilFaceState, StencilOperation,
            StencilState, StoreOp, TextureFormat, TextureSampleType, TextureView,
            TextureViewDimension, VertexAttribute, VertexFormat, VertexState, VertexStepMode,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ViewDepthTexture, ViewTarget},
    },
};

fn descriptor(
    layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    format: TextureFormat,
    entry: &'static str,
    fragment: Option<&'static str>,
    target: bool,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some(format!("native shadow {entry} {fragment:?}").into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            buffers: if entry == "volume" {
                vec![VertexBufferLayout {
                    array_stride: 16,
                    step_mode: VertexStepMode::Vertex,
                    attributes: vec![VertexAttribute {
                        format: VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 0,
                    }],
                }]
            } else {
                Vec::new()
            },
            ..default()
        },
        fragment: fragment.map(|entry| FragmentState {
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            targets: if target {
                vec![Some(ColorTargetState {
                    format,
                    blend: Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::Dst,
                            dst_factor: BlendFactor::Zero,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::DstAlpha,
                            dst_factor: BlendFactor::Zero,
                            operation: BlendOperation::Add,
                        },
                    }),
                    write_mask: ColorWrites::ALL,
                })]
            } else {
                Vec::new()
            },
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: TextureFormat::Depth24PlusStencil8,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        ..default()
    }
}
pub(super) fn register(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Frame>()
        .init_resource::<crate::render::occlusion::Stencil>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            Core3d,
            draw.after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        );
}

#[derive(bevy::ecs::system::SystemParam)]
struct Extracted<'w, 's> {
    frame: Extract<'w, 's, Res<'static, Frame>>,
}
fn extract(input: Extracted, mut output: ResMut<Frame>) {
    let Extracted { frame } = input;
    output.vertices.clone_from(&frame.vertices);
    output.color = frame.color;
}

struct Pipelines {
    samples: u32,
    format: TextureFormat,
    mask: u32,
    layout: BindGroupLayoutDescriptor,
    seed: CachedRenderPipelineId,
    front: CachedRenderPipelineId,
    back: CachedRenderPipelineId,
    resolve: CachedRenderPipelineId,
}

fn pipelines(
    cache: &PipelineCache,
    shader: &Handle<Shader>,
    format: TextureFormat,
    mask: u32,
    samples: u32,
) -> Pipelines {
    let layout = BindGroupLayoutDescriptor::new(
        "native shadow depth and color",
        &[
            BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Depth,
                    view_dimension: TextureViewDimension::D2,
                    multisampled: samples > 1,
                },
                count: None,
            },
            BindGroupLayoutEntry {
                binding: 1,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: BufferSize::new(16),
                },
                count: None,
            },
        ],
    );
    let mut seed = descriptor(
        &layout,
        shader,
        format,
        "fullscreen",
        Some("copy_depth"),
        false,
    );
    let depth = seed.depth_stencil.as_mut().expect("shadow depth");
    depth.depth_write_enabled = Some(true);
    depth.depth_compare = Some(CompareFunction::Always);
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut seed, samples);
    let seed = cache.queue_render_pipeline(seed);
    let mut front = descriptor(&layout, shader, format, "volume", None, false);
    front.primitive.cull_mode = Some(Face::Back);
    front.depth_stencil.as_mut().expect("shadow depth").stencil =
        shadow_stencil(mask, StencilOperation::IncrementWrap);
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut front, samples);
    let front = cache.queue_render_pipeline(front);
    let mut back = descriptor(&layout, shader, format, "volume", None, false);
    back.primitive.cull_mode = Some(Face::Front);
    back.depth_stencil.as_mut().expect("shadow depth").stencil =
        shadow_stencil(mask, StencilOperation::DecrementClamp);
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut back, samples);
    let back = cache.queue_render_pipeline(back);
    let mut resolve = descriptor(
        &layout,
        shader,
        format,
        "fullscreen",
        Some("shadow_color"),
        true,
    );
    let depth = resolve.depth_stencil.as_mut().expect("shadow depth");
    depth.depth_compare = Some(CompareFunction::Always);
    depth.stencil = stencil(CompareFunction::LessEqual, StencilOperation::Keep);
    depth.stencil.write_mask = 0;
    depth.stencil.read_mask = (!mask) & 255;
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut resolve, samples);
    let resolve = cache.queue_render_pipeline(resolve);
    Pipelines {
        samples,
        format,
        mask,
        layout,
        seed,
        front,
        back,
        resolve,
    }
}

const fn stencil(compare: CompareFunction, pass_op: StencilOperation) -> StencilState {
    let face = StencilFaceState {
        compare,
        fail_op: StencilOperation::Keep,
        depth_fail_op: StencilOperation::Keep,
        pass_op,
    };
    StencilState {
        front: face,
        back: face,
        read_mask: 255,
        write_mask: 255,
    }
}

const fn shadow_stencil(mask: u32, operation: StencilOperation) -> StencilState {
    let mut value = stencil(
        if mask == 0 {
            CompareFunction::Always
        } else if mask == 128 {
            CompareFunction::NotEqual
        } else {
            CompareFunction::GreaterEqual
        },
        operation,
    );
    value.read_mask = mask;
    value
}

#[derive(Default)]
struct State {
    pipelines: Option<Pipelines>,
}

#[derive(bevy::ecs::system::SystemParam)]
struct Inputs<'w> {
    cache: Res<'w, PipelineCache>,
    assets: Res<'w, AssetServer>,
    device: Res<'w, RenderDevice>,
}
fn draw(
    view: ViewQuery<(&ViewTarget, &ViewDepthTexture, Option<&ShadowVolumePass>)>,
    frame: Res<Frame>,
    inputs: Inputs,
    mut state: Local<State>,
    mut shared: ResMut<crate::render::occlusion::Stencil>,
    mut ctx: RenderContext,
) {
    let Inputs {
        cache,
        assets,
        device,
    } = inputs;
    let (cache, assets, device, frame) = (
        cache.into_inner(),
        assets.into_inner(),
        device.into_inner(),
        frame.into_inner(),
    );
    let (target, depth, marker) = view.into_inner();
    if marker.is_none() || frame.vertices.is_empty() {
        return;
    }
    let format = target.main_texture_format();
    let samples = depth.texture.sample_count();
    if state.pipelines.as_ref().is_none_or(|pipeline| {
        pipeline.format != format || pipeline.mask != shared.mask || pipeline.samples != samples
    }) {
        state.pipelines = Some(pipelines(
            cache,
            &assets.load("embedded://generals_client/models/model_shadow_volume.wgsl"),
            format,
            shared.mask,
            samples,
        ));
    }
    let size = UVec2::new(depth.texture.width(), depth.texture.height());
    shared.ensure(device, size, samples);
    let pipelines = state.pipelines.as_ref().expect("shadow pipelines");
    let (Some(seed), Some(front), Some(back), Some(resolve)) = (
        cache.get_render_pipeline(pipelines.seed),
        cache.get_render_pipeline(pipelines.front),
        cache.get_render_pipeline(pipelines.back),
        cache.get_render_pipeline(pipelines.resolve),
    ) else {
        return;
    };
    let data: Vec<u8> = frame
        .vertices
        .iter()
        .flatten()
        .flat_map(|value| value.to_ne_bytes())
        .collect();
    let vertices = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("native silhouette wall vertices"),
        contents: &data,
        usage: BufferUsages::VERTEX,
    });
    let color: Vec<u8> = frame.color.into_iter().flat_map(f32::to_ne_bytes).collect();
    let color = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("native shadow color"),
        contents: &color,
        usage: BufferUsages::UNIFORM,
    });
    let group = device.create_bind_group(
        Some("native shadow inputs"),
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((depth.view(), color.as_entire_binding())),
    );
    let stencil = shared.view.as_ref().expect("shadow attachment");
    seed_depth(&mut ctx, stencil, &group, seed, shared.mask);
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("native shadow front then back counts"),
            color_attachments: &[],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: stencil,
                depth_ops: Some(Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                }),
                stencil_ops: Some(Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &group, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        let count = u32::try_from(frame.vertices.len()).expect("shadow vertex count");
        pass.set_stencil_reference(128);
        pass.set_render_pipeline(front);
        pass.draw(0..count, 0..1);
        pass.set_render_pipeline(back);
        pass.draw(0..count, 0..1);
    }
    resolve_color(&mut ctx, target, stencil, &group, resolve);
}

fn seed_depth(
    ctx: &mut RenderContext,
    stencil: &TextureView,
    group: &BindGroup,
    pipeline: &RenderPipeline,
    mask: u32,
) {
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("native shadow depth seed"),
            color_attachments: &[],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: stencil,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(0.0),
                    store: StoreOp::Store,
                }),
                stencil_ops: Some(Operations {
                    load: if mask == 0 {
                        LoadOp::Clear(0)
                    } else {
                        LoadOp::Load
                    },
                    store: StoreOp::Store,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn resolve_color(
    ctx: &mut RenderContext,
    target: &ViewTarget,
    stencil: &TextureView,
    group: &BindGroup,
    pipeline: &RenderPipeline,
) {
    let attachment = Some(target.get_color_attachment());
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("native shadow multiplicative resolve"),
        color_attachments: &[attachment],
        depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
            view: stencil,
            depth_ops: Some(Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            }),
            stencil_ops: Some(Operations {
                load: LoadOp::Load,
                store: StoreOp::Store,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.set_stencil_reference(1);
    pass.draw(0..3, 0..1);
}
