struct OverlayFrame {
    clip_from_relative: mat4x4<f32>,
    section: vec3<i32>,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> frame: OverlayFrame;

struct Vertex {
    @location(0) block: vec3<i32>,
    @location(1) offset: vec3<f32>,
};

struct Fragment {
    @builtin(position) clip_position: vec4<f32>,
};

const SECTION_SIZE: i32 = 16;
const DEPTH_BIAS_SCALE: f32 = 1.0008;

@vertex
fn vertex(in: Vertex) -> Fragment {
    var out: Fragment;
    let relative = vec3<f32>(in.block - frame.section * SECTION_SIZE) + in.offset;
    var clip = frame.clip_from_relative * vec4<f32>(relative, 1.0);
    clip.z = select(clip.z, min(clip.z * DEPTH_BIAS_SCALE, clip.w), clip.w > 0.0);
    out.clip_position = clip;
    return out;
}

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 0.4);
}
