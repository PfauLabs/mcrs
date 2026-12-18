struct ShadowFrame {
    clip_from_relative: mat4x4<f32>,
    section: vec3<i32>,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> frame: ShadowFrame;
@group(1) @binding(0) var shadow_texture: texture_2d<f32>;
@group(1) @binding(1) var shadow_sampler: sampler;

struct Vertex {
    @location(0) block: vec3<i32>,
    @location(1) offset: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) alpha: f32,
};

struct Fragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
};

const SECTION_SIZE: i32 = 16;

fn linear_to_srgb(stored: vec3<f32>) -> vec3<f32> {
    let low = stored * 12.92;
    let high = 1.055 * pow(max(stored, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, stored <= vec3<f32>(0.0031308));
}

@vertex
fn vertex(in: Vertex) -> Fragment {
    var out: Fragment;
    let relative = vec3<f32>(in.block - frame.section * SECTION_SIZE) + in.offset;
    out.clip_position = frame.clip_from_relative * vec4<f32>(relative, 1.0);
    out.uv = in.uv;
    out.alpha = in.alpha;
    return out;
}

@fragment
fn fragment(in: Fragment) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(shadow_texture, shadow_sampler, in.uv, 0.0);
    let out_alpha = texel.a * in.alpha;
    if out_alpha < 0.004 {
        discard;
    }
    return vec4<f32>(linear_to_srgb(texel.rgb), out_alpha);
}
