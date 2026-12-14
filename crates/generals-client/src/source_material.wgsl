#import bevy_pbr::{mesh_functions, forward_io::Vertex,view_transformations::position_world_to_clip}
// Native world units and renderer units retain their established ratio.
const RENDER_TO_SOURCE: f32 = 10.0;
// Native LightEnvironmentClass::MAX_LIGHTS, matching the Rust uniform payload.
const MAX_LIGHTS: u32 = 4u;

struct Parameters {
    ambient:vec4<f32>,
    diffuse:vec4<f32>,
    emissive:vec4<f32>,
    scene_ambient:vec4<f32>,
    light_color:array<vec4<f32>,MAX_LIGHTS>,
    light_direction:array<vec4<f32>,MAX_LIGHTS>,
    point_position:array<vec4<f32>,MAX_LIGHTS>,
    point_ambient:array<vec4<f32>,MAX_LIGHTS>,
    terrain_lights:u32,
    alpha_test:f32,
    vertex_diffuse:u32,
    opacity:f32,
    primary_gradient:u32,
    shroud_extent:vec4<f32>,
    uv_transform:vec4<f32>,
    detail_uv_transform:vec4<f32>,
    detail_color:u32,
    detail_alpha:u32,
    shroud_mode:u32,
    terrain_noise:vec4<f32>,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> material:Parameters;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var color_texture:texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var color_sampler:sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(3) var shroud_texture:texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(4) var shroud_sampler:sampler;

@group(#{MATERIAL_BIND_GROUP}) @binding(5) var detail_texture:texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(6) var detail_sampler:sampler;

@group(#{MATERIAL_BIND_GROUP}) @binding(7) var clouds:texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(8) var cloud_sampler:sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(9) var macro_texture:texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(10) var macro_sampler:sampler;

struct SourceVertexOutput {
    @builtin(position) position:vec4<f32>,
    @location(0) world_position:vec4<f32>,
    @location(1) uv:vec2<f32>,
    @location(2) color:vec4<f32>,
    @location(3) @interpolate(flat) clear_drawable:u32,
    @location(4) detail_uv:vec2<f32>,
}

@vertex
fn vertex(vertex:Vertex)->SourceVertexOutput {
    var out:SourceVertexOutput;
    let world_from_local=mesh_functions::get_world_from_local(vertex.instance_index);
    out.world_position=mesh_functions::mesh_position_local_to_world(world_from_local,vec4<f32>(vertex.position,1.0));
    out.position=position_world_to_clip(out.world_position.xyz);
    let instance_tag=mesh_functions::get_tag(vertex.instance_index);
    var lighting_normal:vec3<f32>;
    // Native HLOD child MeshClass ObjectScale stays 1: setting the HLOD root's
    // ObjectScale does not propagate it. Use the full inverse transpose without
    // normalization, including nonuniform/sheared bones and scaled roots.
    if((instance_tag&2u)!=0u){
        let local_from_world=mesh_functions::get_local_from_world(vertex.instance_index);
        lighting_normal=(transpose(local_from_world)*vec4<f32>(vertex.normal,0.0)).xyz;
    } else {
        let world_normal=mesh_functions::mesh_normal_local_to_world(vertex.normal,vertex.instance_index);
        lighting_normal=normalize(world_normal);
    }
    out.uv=vertex.uv*material.uv_transform.xy+material.uv_transform.zw;
    out.detail_uv=vec2<f32>(0.0);
#ifdef VERTEX_UVS_B
    out.detail_uv=vertex.uv_b*material.detail_uv_transform.xy+material.detail_uv_transform.zw;
#endif
    var diffuse=vec3<f32>(0.0);
    var point_ambient=vec3<f32>(0.0);
    for(var index=0u;index<MAX_LIGHTS;index+=1u) {
        var direction=-material.light_direction[index].xyz;
        var attenuation=1.0;
        let point=material.point_position[index];
        if(point.w>0.0){
            let delta=point.xyz-out.world_position.xyz;
            let distance=length(delta)*RENDER_TO_SOURCE;
            direction=vec3<f32>(0.0);
            if(distance>0.0){direction=normalize(delta);}
            attenuation=0.0;
            if(distance<=point.w){
                let linear=material.light_direction[index].w;
                attenuation=1.0/(1.0+linear*distance+material.point_ambient[index].w*distance*distance);
            }
            point_ambient+=material.point_ambient[index].xyz*attenuation;
        }
        diffuse+=material.light_color[index].xyz*max(dot(lighting_normal,direction),0.0)*attenuation;
    }
    // W3DDisplay::setTimeOfDay installs zero specular for each directional light.
    // MeshMatDescClass::Configure_Material selects COLOR1 when the pass has DCG.
    let diffuse_color=select(material.diffuse,vertex.color,material.vertex_diffuse==1u);
    let lit=material.ambient.xyz*(material.scene_ambient.xyz+point_ambient)+diffuse_color.xyz*diffuse+material.emissive.xyz;
    out.color=vec4<f32>(clamp(lit,vec3<f32>(0.0),vec3<f32>(1.0)),diffuse_color.w);
    if(material.vertex_diffuse==0u){out.color.a*=vertex.color.a;}
    if(material.vertex_diffuse==2u){out.color=vec4<f32>(floor(out.color.rgb*vertex.color.rgb*255.0)/255.0,1.0);}
    // HeightMap::doTheDynamicLight packs the CPU-updated terrain vertex RGB.
    if(material.terrain_lights!=0u){out.color=vertex.color;}
    // W3D PointGroup/StreakRenderer use PRELIT_DIFFUSE vertex RGBA.
    // Terrain scorch also uses prelit RGBA, then receives the terrain shroud pass.
    if(material.vertex_diffuse>=3u){out.color=vertex.color;}
    // ShaderClass::Apply, GRADIENT_DISABLE with texturing: select texture RGBA.
    // Keep the drawable opacity override independent of material/vertex alpha.
    if(material.primary_gradient==0u){out.color=vec4<f32>(1.0);}
    out.clear_drawable=instance_tag&1u;
    out.color.a*=material.opacity;
    return out;
}

@fragment
fn fragment(input:SourceVertexOutput)->@location(0) vec4<f32> {
    var shroud=vec3<f32>(1.0);
    if(material.shroud_mode!=1u && material.shroud_extent.x>0.0){
        let point=vec2<f32>(input.world_position.x,-input.world_position.z);
        let uv=(point+material.shroud_extent.zw)/material.shroud_extent.xy;
        shroud=textureSample(shroud_texture,shroud_sampler,uv).rgb;
    }
    if(material.shroud_mode==2u){return vec4<f32>(shroud,1.0);}
    var color=textureSample(color_texture,color_sampler,input.uv)*input.color;
    if(material.detail_color!=0u || material.detail_alpha!=0u){
        let detail=textureSample(detail_texture,detail_sampler,input.detail_uv);
        color=combine_detail(color,detail,material.detail_color,material.detail_alpha);
    }
    // TerrainShader2Stage::STRETCH_FACTOR covers 63/2 ten-unit map cells.
    let noise_uv=vec2<f32>(input.world_position.x,-input.world_position.z)*(RENDER_TO_SOURCE/315.0);
    if(material.terrain_noise.z!=0.0){
        let cloud=textureSample(clouds,cloud_sampler,noise_uv+material.terrain_noise.xy);
        color*=cloud;
    }
    if(material.terrain_noise.w!=0.0){
#ifdef TERRAIN_MACRO_BASE
        color*=terrain_macro(noise_uv);
#else
        color*=textureSample(macro_texture,macro_sampler,noise_uv);
#endif
    }
    if(color.a<material.alpha_test){discard;}
    // RTS3DScene only installs the projected shroud pass on non-clear drawables.
    if(material.shroud_mode==0u && material.vertex_diffuse!=3u && input.clear_drawable==0u){
        color=vec4<f32>(color.rgb*shroud,color.a);
    }
    // World cameras retain D3D8 encoded RGB through modulation and blending.
    // Bevy converts once when compositing that framebuffer into the display.
    return color;
}

#ifdef TERRAIN_MACRO_BASE
// D3D terrain macro: MIN=POINT, MAG=LINEAR, MIP=NONE. Metal's zero-LOD
// sampler clamp selects MAG even for a minifying footprint. Preserve the
// pre-clamp footprint decision explicitly, without sampling allocated mips.
fn terrain_macro(uv:vec2<f32>)->vec4<f32>{
    let size=vec2<f32>(textureDimensions(macro_texture,0));
    let texels=uv*size;
    let horizontal=dpdx(texels);
    let vertical=dpdy(texels);
    let footprint=max(dot(horizontal,horizontal),dot(vertical,vertical));
    if(footprint>1.0){
        let wrapped=vec2<i32>(floor(fract(uv)*size));
        return textureLoad(macro_texture,wrapped,0);
    }
    return textureSampleLevel(macro_texture,macro_sampler,uv,0.0);
}
#endif

// ShaderClass::Apply usually binds stage-one TEXTURE as arg1 and CURRENT as arg2.
// MODALPHAADDCOLOR specifically binds CURRENT as arg1.
// Preserve the implemented argument order, including SUB/BLEND names whose
// source enum comments describe the opposite operands.
fn combine_detail(current:vec4<f32>,detail:vec4<f32>,color_op:u32,alpha_op:u32)->vec4<f32>{
    var rgb=current.rgb;
    switch color_op {
        case 1u: {rgb=detail.rgb;}
        case 2u: {rgb=detail.rgb*current.rgb;}
        case 3u: {rgb=detail.rgb+current.rgb-detail.rgb*current.rgb;}
        case 4u: {rgb=detail.rgb+current.rgb;}
        case 5u: {rgb=detail.rgb-current.rgb;}
        case 6u: {rgb=current.rgb-detail.rgb;}
        case 7u: {rgb=detail.rgb*detail.a+current.rgb*(1.0-detail.a);}
        case 8u: {rgb=detail.rgb*current.a+current.rgb*(1.0-current.a);}
        case 9u: {rgb=detail.rgb+current.rgb-vec3<f32>(0.5);}
        case 10u: {rgb=(detail.rgb+current.rgb-vec3<f32>(0.5))*2.0;}
        case 11u: {rgb=detail.rgb*current.rgb*2.0;}
        case 12u: {rgb=current.rgb+current.a*detail.rgb;}
        default: {}
    }
    var alpha=current.a;
    switch alpha_op {
        case 1u: {alpha=detail.a;}
        case 2u: {alpha=detail.a*current.a;}
        case 3u: {alpha=detail.a+current.a-detail.a*current.a;}
        default: {}
    }
    return clamp(vec4<f32>(rgb,alpha),vec4<f32>(0.0),vec4<f32>(1.0));
}
