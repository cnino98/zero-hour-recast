use super::{Frame, Kind, OcclusionPreparePass, OcclusionResolvePass, Paint};
use bevy::{
    core_pipeline::{Core3dSystems, schedule::Core3d},
    mesh::VertexBufferLayout,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp,
        render_asset::RenderAssets,
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntry,
            BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState,
            BufferBindingType, BufferInitDescriptor, BufferSize, BufferUsages,
            CachedRenderPipelineId, ColorTargetState, ColorWrites, CompareFunction, DepthBiasState,
            DepthStencilState, Extent3d, Face, FragmentState, LoadOp, Operations, PipelineCache,
            RenderPassDepthStencilAttachment, RenderPassDescriptor, RenderPipelineDescriptor,
            SamplerBindingType, ShaderStages, StencilFaceState, StencilOperation, StencilState,
            StoreOp, Texture, TextureDescriptor, TextureDimension, TextureFormat,
            TextureSampleType, TextureUsages, TextureView, TextureViewDescriptor,
            TextureViewDimension, VertexAttribute, VertexFormat, VertexState, VertexStepMode,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::{FallbackImage, GpuImage},
        view::{ViewDepthTexture, ViewTarget},
    },
};
use std::collections::HashMap;

#[derive(Resource, Default)]
pub struct Stencil {
    pub view: Option<TextureView>,
    texture: Option<Texture>,
    size: UVec2,
    samples: u32,
    pub mask: u32,
}
impl Stencil {
    pub fn ensure(&mut self, device: &RenderDevice, size: UVec2, samples: u32) {
        if self.size == size && self.samples == samples && self.view.is_some() {
            return;
        }
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("source shared player and shadow stencil"),
            size: Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: TextureDimension::D2,
            format: TextureFormat::Depth24PlusStencil8,
            usage: TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.view = Some(texture.create_view(&TextureViewDescriptor::default()));
        self.texture = Some(texture);
        self.size = size;
        self.samples = samples;
    }
}
pub(super) fn register(app: &mut App) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .init_resource::<Frame>()
        .init_resource::<Stencil>()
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
    *output = frame.clone();
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    kind: Kind,
    write: bool,
    compare: CompareFunction,
    double: bool,
}
struct Pipelines {
    samples: u32,
    format: TextureFormat,
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    seed: CachedRenderPipelineId,
    resolve: CachedRenderPipelineId,
    collapse: CachedRenderPipelineId,
    paint: HashMap<Key, CachedRenderPipelineId>,
}
const fn face(
    compare: CompareFunction,
    fail: StencilOperation,
    pass: StencilOperation,
) -> StencilFaceState {
    StencilFaceState {
        compare,
        fail_op: fail,
        depth_fail_op: StencilOperation::Keep,
        pass_op: pass,
    }
}
fn descriptor(
    layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    entry: &'static str,
    fragment: &'static str,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some(format!("native occlusion {entry} {fragment}").into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            buffers: if entry == "mesh" {
                vec![VertexBufferLayout {
                    array_stride: 36,
                    step_mode: VertexStepMode::Vertex,
                    attributes: vec![
                        VertexAttribute {
                            format: VertexFormat::Float32x4,
                            offset: 0,
                            shader_location: 0,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32x2,
                            offset: 16,
                            shader_location: 1,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32x2,
                            offset: 24,
                            shader_location: 2,
                        },
                        VertexAttribute {
                            format: VertexFormat::Float32,
                            offset: 32,
                            shader_location: 3,
                        },
                    ],
                }]
            } else {
                vec![]
            },
            ..default()
        },
        fragment: Some(FragmentState {
            shader: shader.clone(),
            entry_point: Some(fragment.into()),
            targets: vec![],
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: TextureFormat::Depth24PlusStencil8,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::Always),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        ..default()
    }
}
fn input_layout(samples: u32) -> BindGroupLayoutDescriptor {
    let texture = |binding, depth| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture {
            sample_type: if depth {
                TextureSampleType::Depth
            } else {
                TextureSampleType::Float { filterable: true }
            },
            view_dimension: TextureViewDimension::D2,
            multisampled: depth && samples > 1,
        },
        count: None,
    };
    let filtering = |binding| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Sampler(SamplerBindingType::Filtering),
        count: None,
    };
    BindGroupLayoutDescriptor::new(
        "occlusion source inputs",
        &[
            texture(0, true),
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
            texture(2, false),
            filtering(3),
            texture(4, false),
            filtering(5),
        ],
    )
}
fn pipelines(
    cache: &PipelineCache,
    shader: Handle<Shader>,
    format: TextureFormat,
    samples: u32,
) -> Pipelines {
    let layout = input_layout(samples);
    let mut seed = descriptor(&layout, &shader, "fullscreen", "copy_depth");
    seed.depth_stencil
        .as_mut()
        .expect("depth")
        .depth_write_enabled = Some(true);
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut seed, samples);
    let seed = cache.queue_render_pipeline(seed);
    let mut resolve = descriptor(&layout, &shader, "fullscreen", "color");
    resolve.fragment.as_mut().expect("fragment").targets = vec![Some(ColorTargetState {
        format,
        blend: Some(BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::SrcAlpha,
                dst_factor: BlendFactor::OneMinusSrcAlpha,
                operation: BlendOperation::Add,
            },
            alpha: BlendComponent {
                src_factor: BlendFactor::SrcAlpha,
                dst_factor: BlendFactor::OneMinusSrcAlpha,
                operation: BlendOperation::Add,
            },
        }),
        write_mask: ColorWrites::ALL,
    })];
    let stencil = face(
        CompareFunction::Equal,
        StencilOperation::Keep,
        StencilOperation::Keep,
    );
    resolve.depth_stencil.as_mut().expect("depth").stencil = StencilState {
        front: stencil,
        back: stencil,
        read_mask: 255,
        write_mask: 0,
    };
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut resolve, samples);
    let resolve = cache.queue_render_pipeline(resolve);
    let mut collapse = descriptor(&layout, &shader, "fullscreen", "paint");
    // Ref 128 < stencil means an occluded player. All other pixels clear.
    let stencil = face(
        CompareFunction::Less,
        StencilOperation::Zero,
        StencilOperation::Replace,
    );
    collapse.depth_stencil.as_mut().expect("depth").stencil = StencilState {
        front: stencil,
        back: stencil,
        read_mask: 255,
        write_mask: 255,
    };
    // Paint reads mesh interpolants: use a fullscreen depth-copy fragment,
    // disabling its depth write while retaining the stencil operation.
    collapse.fragment.as_mut().expect("fragment").entry_point = Some("copy_depth".into());
    crate::settings::graphics_settings::msaa::depth_pipeline(&mut collapse, samples);
    let collapse = cache.queue_render_pipeline(collapse);
    Pipelines {
        samples,
        format,
        layout,
        shader,
        seed,
        resolve,
        collapse,
        paint: HashMap::new(),
    }
}
impl Pipelines {
    fn paint(&mut self, cache: &PipelineCache, paint: &Paint) -> CachedRenderPipelineId {
        let key = Key {
            kind: paint.kind,
            write: paint.depth_write,
            compare: paint.depth_compare.unwrap_or(CompareFunction::GreaterEqual),
            double: paint.double_sided,
        };
        *self.paint.entry(key).or_insert_with(|| {
            let mut descriptor = descriptor(&self.layout, &self.shader, "mesh", "paint");
            descriptor.primitive.cull_mode = (!key.double).then_some(Face::Back);
            let depth = descriptor.depth_stencil.as_mut().expect("depth");
            depth.depth_write_enabled = Some(key.write);
            depth.depth_compare = Some(key.compare);
            let stencil = if key.kind == Kind::Translucent {
                face(
                    CompareFunction::Never,
                    StencilOperation::Replace,
                    StencilOperation::Keep,
                )
            } else {
                face(
                    CompareFunction::Always,
                    StencilOperation::Keep,
                    StencilOperation::Replace,
                )
            };
            depth.stencil = StencilState {
                front: stencil,
                back: stencil,
                read_mask: 255,
                write_mask: match key.kind {
                    Kind::Plain | Kind::Prelude => 0,
                    Kind::Occluder => 128,
                    _ => 255,
                },
            };
            crate::settings::graphics_settings::msaa::depth_pipeline(&mut descriptor, self.samples);
            cache.queue_render_pipeline(descriptor)
        })
    }
}
fn group(
    device: &RenderDevice,
    cache: &PipelineCache,
    layout: &BindGroupLayoutDescriptor,
    depth: &TextureView,
    parameters: [f32; 4],
    primary: &GpuImage,
    detail: &GpuImage,
) -> BindGroup {
    let bytes: Vec<u8> = parameters.into_iter().flat_map(f32::to_ne_bytes).collect();
    let uniform = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("occlusion material alpha"),
        contents: &bytes,
        usage: BufferUsages::UNIFORM,
    });
    device.create_bind_group(
        Some("source occlusion inputs"),
        &cache.get_bind_group_layout(layout),
        &BindGroupEntries::sequential((
            depth,
            uniform.as_entire_binding(),
            &primary.texture_view,
            &primary.sampler,
            &detail.texture_view,
            &detail.sampler,
        )),
    )
}
#[derive(bevy::ecs::system::SystemParam)]
struct Inputs<'w> {
    frame: Res<'w, Frame>,
    cache: Res<'w, PipelineCache>,
    assets: Res<'w, AssetServer>,
    device: Res<'w, RenderDevice>,
    images: Res<'w, RenderAssets<GpuImage>>,
    fallback: Res<'w, FallbackImage>,
}
fn draw(
    view: ViewQuery<(
        &ViewTarget,
        &ViewDepthTexture,
        Option<&OcclusionPreparePass>,
        Option<&OcclusionResolvePass>,
    )>,
    inputs: Inputs,
    mut stencil: ResMut<Stencil>,
    mut state: Local<Option<Pipelines>>,
    mut ctx: RenderContext,
) {
    let Inputs {
        frame,
        cache,
        assets,
        device,
        images,
        fallback,
    } = inputs;
    let (frame, cache, assets, device, images, fallback) = (
        frame.into_inner(),
        cache.into_inner(),
        assets.into_inner(),
        device.into_inner(),
        images.into_inner(),
        fallback.into_inner(),
    );
    let (target, depth, prepare, resolve) = view.into_inner();
    if prepare.is_none() && resolve.is_none() {
        return;
    }
    let samples = depth.texture.sample_count();
    if prepare.is_some() {
        stencil.mask = 0;
    }
    if state.as_ref().is_none_or(|state| {
        state.format != target.main_texture_format() || state.samples != samples
    }) {
        *state = Some(pipelines(
            cache,
            assets.load("embedded://generals_client/render/occlusion.wgsl"),
            target.main_texture_format(),
            samples,
        ));
    }
    let state = state.as_mut().expect("occlusion pipelines");
    let ids: Vec<_> = frame
        .paints
        .iter()
        .map(|paint| state.paint(cache, paint))
        .collect();
    if cache.get_render_pipeline(state.seed).is_none()
        || cache.get_render_pipeline(state.resolve).is_none()
        || cache.get_render_pipeline(state.collapse).is_none()
        || ids
            .iter()
            .any(|&id| cache.get_render_pipeline(id).is_none())
    {
        return;
    }
    stencil.ensure(
        device,
        UVec2::new(depth.texture.width(), depth.texture.height()),
        samples,
    );
    let pass = Pass {
        cache,
        device,
        images,
        white: &fallback.d2,
        state,
        depth,
        attachment: stencil.view.as_ref().expect("stencil"),
    };
    if prepare.is_some() {
        pass.prepare(frame, &ids, &mut ctx);
    } else {
        pass.resolve(frame, target, &mut ctx);
        stencil.mask = frame.mask;
    }
}

struct Pass<'a> {
    cache: &'a PipelineCache,
    device: &'a RenderDevice,
    images: &'a RenderAssets<GpuImage>,
    white: &'a GpuImage,
    state: &'a Pipelines,
    depth: &'a ViewDepthTexture,
    attachment: &'a TextureView,
}
impl Pass<'_> {
    fn attachment(&self, clear: bool) -> RenderPassDepthStencilAttachment<'_> {
        RenderPassDepthStencilAttachment {
            view: self.attachment,
            depth_ops: Some(Operations {
                load: if clear {
                    LoadOp::Clear(0.)
                } else {
                    LoadOp::Load
                },
                store: StoreOp::Store,
            }),
            stencil_ops: Some(Operations {
                load: if clear {
                    LoadOp::Clear(0)
                } else {
                    LoadOp::Load
                },
                store: StoreOp::Store,
            }),
        }
    }
    fn seed(&self, ctx: &mut RenderContext) {
        let (cache, device, state, depth) = (self.cache, self.device, self.state, self.depth);
        let white = self.white;
        let default_group = group(
            device,
            cache,
            &state.layout,
            depth.view(),
            [0.; 4],
            white,
            white,
        );

        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("source occlusion terrain depth seed"),
            color_attachments: &[],
            depth_stencil_attachment: Some(self.attachment(true)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_render_pipeline(cache.get_render_pipeline(state.seed).expect("seed"));
        pass.set_bind_group(0, &default_group, &[]);
        pass.draw(0..3, 0..1);
    }
    fn prepare(&self, frame: &Frame, ids: &[CachedRenderPipelineId], ctx: &mut RenderContext) {
        let (cache, device, images, state, depth) =
            (self.cache, self.device, self.images, self.state, self.depth);
        let white = self.white;

        self.seed(ctx);
        let draws: Vec<_> = frame
            .paints
            .iter()
            .zip(ids)
            .filter_map(|(paint, id)| {
                let primary = if let Some(texture) = &paint.texture {
                    images.get(texture.id())?
                } else {
                    white
                };
                let detail = if let Some(texture) = &paint.detail {
                    images.get(texture.id())?
                } else {
                    white
                };
                let group = group(
                    device,
                    cache,
                    &state.layout,
                    depth.view(),
                    [
                        paint.alpha_test,
                        f32::from(
                            u8::try_from(paint.detail_alpha).expect("detail alpha operation"),
                        ),
                        0.,
                        0.,
                    ],
                    primary,
                    detail,
                );
                let bytes: Vec<u8> = paint
                    .vertices
                    .iter()
                    .flatten()
                    .flat_map(|value| value.to_ne_bytes())
                    .collect();
                let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
                    label: Some("live source occlusion geometry"),
                    contents: &bytes,
                    usage: BufferUsages::VERTEX,
                });
                Some((
                    *id,
                    group,
                    buffer,
                    paint.reference,
                    u32::try_from(paint.vertices.len()).expect("vertex count"),
                ))
            })
            .collect();
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("source player then normal then structure stencil"),
            color_attachments: &[],
            depth_stencil_attachment: Some(self.attachment(false)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        for (id, group, buffer, reference, count) in &draws {
            pass.set_render_pipeline(cache.get_render_pipeline(*id).expect("paint"));
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_stencil_reference(*reference);
            pass.draw(0..*count, 0..1);
        }
    }
    fn resolve(&self, frame: &Frame, target: &ViewTarget, ctx: &mut RenderContext) {
        let (cache, device, state, depth) = (self.cache, self.device, self.state, self.depth);
        let white = self.white;
        let default_group = group(
            device,
            cache,
            &state.layout,
            depth.view(),
            [0.; 4],
            white,
            white,
        );

        let colors: Vec<_> = frame
            .colors
            .iter()
            .map(|(reference, color)| {
                (
                    *reference,
                    group(
                        device,
                        cache,
                        &state.layout,
                        depth.view(),
                        *color,
                        white,
                        white,
                    ),
                )
            })
            .collect();
        let color = Some(target.get_color_attachment());
        {
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some("source behind-building player colors"),
                color_attachments: &[color],
                depth_stencil_attachment: Some(self.attachment(false)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_render_pipeline(cache.get_render_pipeline(state.resolve).expect("resolve"));
            for (reference, group) in &colors {
                pass.set_bind_group(0, group, &[]);
                pass.set_stencil_reference(*reference);
                pass.draw(0..3, 0..1);
            }
        }
        if frame.collapse {
            let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
                label: Some("source eight-player shadow stencil reservation"),
                color_attachments: &[],
                depth_stencil_attachment: Some(self.attachment(false)),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_render_pipeline(cache.get_render_pipeline(state.collapse).expect("collapse"));
            pass.set_bind_group(0, &default_group, &[]);
            pass.set_stencil_reference(128);
            pass.draw(0..3, 0..1);
        }
    }
}
