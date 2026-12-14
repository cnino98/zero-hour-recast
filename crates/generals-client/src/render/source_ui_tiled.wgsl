#import "embedded://bevy_ui_render/ui_texture_slice.wgsl" as native
#import bevy_render::color_operations::linear_rgb_to_srgb

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) texture_slices: vec4<f32>,
    @location(4) target_slices: vec4<f32>,
    @location(5) repeat: vec4<f32>,
    @location(6) atlas: vec4<f32>,
) -> native::UiVertexOutput {
    return native::vertex(position, uv, color, texture_slices, target_slices, repeat, atlas);
}

@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

@fragment
fn fragment(in: native::UiVertexOutput) -> @location(0) vec4<f32> {
    let uv = native::map_uvs_to_slice(in.uv, in.target_slices, in.texture_slices, in.repeat);
    let atlas_uv = in.atlas_rect.xy + uv * (in.atlas_rect.zw - in.atlas_rect.xy);
    let sampled = textureSample(image, image_sampler, atlas_uv);
    return vec4(linear_rgb_to_srgb(in.color.rgb) * sampled.rgb, in.color.a * sampled.a);
}
