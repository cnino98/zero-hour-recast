#ifdef NATIVE_MSAA
@group(0) @binding(0) var scene_depth: texture_depth_multisampled_2d;
#else
@group(0) @binding(0) var scene_depth: texture_depth_2d;
#endif
@group(0) @binding(1) var<uniform> color: vec4<f32>;

@vertex fn fullscreen(@builtin(vertex_index) index:u32)->@builtin(position) vec4<f32> {
    let xy=vec2<f32>(f32((index<<1u)&2u),f32(index&2u));
    return vec4<f32>(xy*2.0-1.0,0.0,1.0);
}
@vertex fn volume(@location(0) clip:vec4<f32>)->@builtin(position) vec4<f32> {
    return clip;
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
@fragment fn shadow_color()->@location(0) vec4<f32> {return color;}
