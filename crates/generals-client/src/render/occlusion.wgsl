#ifdef NATIVE_MSAA
@group(0) @binding(0) var scene_depth:texture_depth_multisampled_2d;
#else
@group(0) @binding(0) var scene_depth:texture_depth_2d;
#endif
@group(0) @binding(1) var<uniform> parameters:vec4<f32>;
@group(0) @binding(2) var primary:texture_2d<f32>;
@group(0) @binding(3) var primary_sampler:sampler;
@group(0) @binding(4) var detail:texture_2d<f32>;
@group(0) @binding(5) var detail_sampler:sampler;
struct Vertex {
    @builtin(position) position:vec4<f32>,
    @location(0) uv:vec2<f32>,
    @location(1) detail_uv:vec2<f32>,
    @location(2) alpha:f32,
}
@vertex fn mesh(@location(0) position:vec4<f32>,@location(1) uv:vec2<f32>,@location(2) detail_uv:vec2<f32>,@location(3) alpha:f32)->Vertex {
    return Vertex(position,uv,detail_uv,alpha);
}
@fragment fn paint(vertex:Vertex) {
    var alpha=textureSample(primary,primary_sampler,vertex.uv).a*vertex.alpha;
    let detail_alpha=textureSample(detail,detail_sampler,vertex.detail_uv).a;
    switch u32(parameters.y) {
        case 1u: {alpha=detail_alpha;}
        case 2u: {alpha=detail_alpha*alpha;}
        case 3u: {alpha=detail_alpha+alpha-detail_alpha*alpha;}
        default: {}
    }
    if clamp(alpha,0.0,1.0)<parameters.x {discard;}
}
@vertex fn fullscreen(@builtin(vertex_index) index:u32)->@builtin(position) vec4<f32> {
    let xy=vec2<f32>(f32((index<<1u)&2u),f32(index&2u));
    return vec4<f32>(xy*2.0-1.0,0.0,1.0);
}
#ifdef NATIVE_MSAA
@fragment fn copy_depth(@builtin(position) position:vec4<f32>, @builtin(sample_index) sample:u32)->@builtin(frag_depth) f32 {
    return textureLoad(scene_depth,vec2<i32>(position.xy),i32(sample));
}
#else
@fragment fn copy_depth(@builtin(position) position:vec4<f32>)->@builtin(frag_depth) f32 {
    return textureLoad(scene_depth,vec2<i32>(position.xy),0);
}
#endif
@fragment fn color()->@location(0) vec4<f32> {return parameters;}
