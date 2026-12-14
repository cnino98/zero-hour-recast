struct Gamma {
    inverse: f32,
}
@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> gamma: Gamma;

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = textureLoad(scene, vec2<i32>(pos.xy), 0);
    // DX8Wrapper::Set_Gamma uses i / 256 and truncates to a 16-bit ramp entry.
    let index = round(clamp(pixel.rgb, vec3(0.0), vec3(1.0)) * 255.0);
    let entry = floor(pow(index / 256.0, vec3(gamma.inverse)) * 65535.0);
    return vec4(entry / 65535.0, pixel.a);
}
