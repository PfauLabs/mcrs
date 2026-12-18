struct ParticleFrame {
    clip_from_relative: mat4x4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: ParticleFrame;
@group(1) @binding(0) var particle_texture: texture_2d<f32>;
@group(1) @binding(1) var particle_sampler: sampler;

struct Instance {
    @location(0) relative_pos: vec3<f32>,
    @location(1) size: f32,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
};

struct Fragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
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

fn linear_to_srgb(stored: vec3<f32>) -> vec3<f32> {
    let low = stored * 12.92;
    let high = 1.055 * pow(max(stored, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, stored <= vec3<f32>(0.0031308));
}

@vertex
fn vertex(@builtin(vertex_index) vid: u32, in: Instance) -> Fragment {
    let corner = quad_corner(vid);
    let world_pos = in.relative_pos
        + frame.camera_right.xyz * (corner.x * in.size)
        + frame.camera_up.xyz * (corner.y * in.size);
    let uv_t = vec2<f32>(corner.x + 0.5, 0.5 - corner.y);
    var out: Fragment;
    out.clip_position = frame.clip_from_relative * vec4<f32>(world_pos, 1.0);
    out.uv = mix(in.uv_rect.xy, in.uv_rect.zw, uv_t);
    out.color = in.color;
    return out;
}

@fragment
fn fragment(in: Fragment) -> @location(0) vec4<f32> {
    let texel = textureSampleLevel(particle_texture, particle_sampler, in.uv, 0.0);
    let alpha = texel.a * in.color.a;
    if alpha < 0.01 {
        discard;
    }
    return vec4<f32>(linear_to_srgb(texel.rgb) * in.color.rgb, alpha);
}
