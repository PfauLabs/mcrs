struct ParticleFrame {
    clip_from_relative: mat4x4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: ParticleFrame;
@group(1) @binding(0) var atlas0: texture_2d_array<f32>;
@group(1) @binding(1) var atlas1: texture_2d_array<f32>;
@group(1) @binding(2) var atlas2: texture_2d_array<f32>;
@group(1) @binding(3) var atlas3: texture_2d_array<f32>;
@group(1) @binding(4) var atlas_sampler: sampler;

struct ChipInstance {
    @location(0) relative_pos: vec3<f32>,
    @location(1) size: f32,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) atlas_info: vec2<u32>,
};

struct Fragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) atlas_info: vec2<u32>,
};

fn quad_corner(vid: u32) -> vec2<f32> {
    switch vid {
        case 0u: { return vec2<f32>(-0.5, -0.5); }
        case 1u: { return vec2<f32>(0.5, -0.5); }
        case 2u: { return vec2<f32>(0.5, 0.5); }
        case 3u: { return vec2<f32>(-0.5, -0.5); }
        case 4u: { return vec2<f32>(0.5, 0.5); }
        default: { return vec2<f32>(-0.5, 0.5); }
    }
}

fn sample_atlas(array_idx: u32, uv: vec2<f32>, layer: u32) -> vec4<f32> {
    switch array_idx {
        case 1u: { return textureSampleLevel(atlas1, atlas_sampler, uv, layer, 0.0); }
        case 2u: { return textureSampleLevel(atlas2, atlas_sampler, uv, layer, 0.0); }
        case 3u: { return textureSampleLevel(atlas3, atlas_sampler, uv, layer, 0.0); }
        default: { return textureSampleLevel(atlas0, atlas_sampler, uv, layer, 0.0); }
    }
}

@vertex
fn vertex(@builtin(vertex_index) vid: u32, in: ChipInstance) -> Fragment {
    let corner = quad_corner(vid);
    let world_pos = in.relative_pos
        + frame.camera_right.xyz * (corner.x * in.size)
        + frame.camera_up.xyz * (corner.y * in.size);
    let uv_t = vec2<f32>(corner.x + 0.5, 0.5 - corner.y);
    var out: Fragment;
    out.clip_position = frame.clip_from_relative * vec4<f32>(world_pos, 1.0);
    out.uv = mix(in.uv_rect.xy, in.uv_rect.zw, uv_t);
    out.color = in.color;
    out.atlas_info = in.atlas_info;
    return out;
}

@fragment
fn fragment(in: Fragment) -> @location(0) vec4<f32> {
    let texel = sample_atlas(in.atlas_info.x, in.uv, in.atlas_info.y);
    let alpha = texel.a * in.color.a;
    if alpha < 0.01 {
        discard;
    }
    return vec4<f32>(texel.rgb * in.color.rgb, alpha);
}
