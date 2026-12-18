import mcrs_minecraft_render_layout::shaders::include::fog::{fog_mix, fog_value};
import mcrs_minecraft_render_layout::shaders::include::lightmap::lightmap_sample;

struct ItemFrame {
    clip_from_space: mat4x4<f32>,
    section_flags: vec4<i32>,
    light_params: vec4<f32>,
    camera_offset_fog: vec4<f32>,
    fog_color: vec4<f32>,
    fog_ramps: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: ItemFrame;
@group(0) @binding(1) var lightmap_levels: texture_2d<f32>;
@group(0) @binding(2) var lightmap_sampler: sampler;

fn face_factor(normal: vec3<f32>, nether: bool) -> f32 {
    let n = normalize(normal);
    let light0 = normalize(vec3<f32>(0.2, 1.0, -0.7));
    let light1 = normalize(vec3<f32>(-0.2, select(1.0, -1.0, nether), 0.7));
    return min(1.0, (max(0.0, dot(n, light0)) + max(0.0, dot(n, light1))) * 0.6 + 0.4);
}

struct ViewmodelVertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) light: vec2<f32>,
};

struct WorldVertexIn {
    @location(0) block: vec3<i32>,
    @location(1) offset: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) color: vec4<f32>,
    @location(4) light: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) light: vec2<f32>,
    @location(3) world_offset: vec3<f32>,
};

@vertex
fn vertex_viewmodel(in: ViewmodelVertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_position = frame.clip_from_space * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.light = in.light;
    out.world_offset = vec3<f32>(0.0);
    return out;
}

@vertex
fn vertex_world(in: WorldVertexIn) -> VertexOut {
    var out: VertexOut;
    let relative = vec3<f32>(in.block - frame.section_flags.xyz * 16) + in.offset;
    out.clip_position = frame.clip_from_space * vec4<f32>(relative, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.light = in.light;
    out.world_offset = relative - frame.camera_offset_fog.xyz;
    return out;
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    if in.color.a < 0.1 {
        discard;
    }
    let shade = face_factor(in.normal, frame.light_params.w > 0.5);
    let light = lightmap_sample(lightmap_levels, lightmap_sampler, in.light.x, in.light.y);
    var rgb = clamp(in.color.rgb * shade * light, vec3<f32>(0.0), vec3<f32>(1.0));
    if frame.camera_offset_fog.w > 0.5 {
        let fog = fog_value(in.world_offset, frame.fog_ramps.xy, frame.fog_ramps.zw);
        rgb = fog_mix(rgb, fog, frame.fog_color.rgb);
    }
    return vec4<f32>(rgb, in.color.a);
}
