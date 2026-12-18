import mcrs_minecraft_render_frame::shaders::finish::from_target;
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

@group(1) @binding(0) var skin_texture: texture_2d<f32>;
@group(1) @binding(1) var skin_sampler: sampler;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

fn face_factor(normal: vec3<f32>, nether: bool) -> f32 {
    let n = normalize(normal);
    let light0 = normalize(vec3<f32>(0.2, 1.0, -0.7));
    let light1 = normalize(vec3<f32>(-0.2, select(1.0, -1.0, nether), 0.7));
    return min(1.0, (max(0.0, dot(n, light0)) + max(0.0, dot(n, light1))) * 0.6 + 0.4);
}

@vertex
fn vertex(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_position = frame.clip_from_space * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.uv = in.uv;
    return out;
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(skin_texture, skin_sampler, in.uv, 0.0);
    if texel.a < 0.1 {
        discard;
    }
    let srgb_skin = select(texel.rgb, from_target(texel.rgb), frame.light_params.z > 0.5);
    let shade = face_factor(in.normal, frame.light_params.w > 0.5);
    let light = lightmap_sample(
        lightmap_levels,
        lightmap_sampler,
        frame.light_params.x,
        frame.light_params.y,
    );
    return vec4<f32>(clamp(srgb_skin * shade * light, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
