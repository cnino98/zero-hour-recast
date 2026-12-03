#import bevy_ui::ui_node as native
#import bevy_render::color_operations::linear_rgb_to_srgb

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) flags: u32,
    @location(4) radius: vec4<f32>,
    @location(5) border: vec4<f32>,
    @location(6) size: vec2<f32>,
    @location(7) point: vec2<f32>,
) -> native::VertexOutput {
    return native::vertex(position, uv, color, flags, radius, border, size, point);
}

@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

@fragment
fn fragment(in: native::VertexOutput) -> @location(0) vec4<f32> {
    let sampled = textureSample(image, image_sampler, in.uv);
    let tint = vec4(linear_rgb_to_srgb(in.color.rgb), in.color.a);
    let texture = sampled;
    // Fixed-function MODULATE precedes SRC_ALPHA / INV_SRC_ALPHA blending.
    let color = select(tint, tint * texture, native::enabled(in.flags, native::TEXTURED));
    if native::enabled(in.flags, native::BORDER_ANY) {
        return native::draw_uinode_border(color, in.point, in.size, in.radius, in.border, in.flags);
    }
    return native::draw_uinode_background(color, in.point, in.size, in.radius, in.border, in.flags);
}
