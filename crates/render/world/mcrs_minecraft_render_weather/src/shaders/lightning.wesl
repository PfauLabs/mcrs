import mcrs_minecraft_render_layout::shaders::include::depth::depth_at;
import mcrs_minecraft_render_layout::shaders::include::fields::SECTION_SIZE;
import mcrs_minecraft_render_layout::shaders::include::fog::fog_value;

struct WeatherFrame {
    clip_from_relative: mat4x4<f32>,
    camera_section: vec4<i32>,
    camera_offset_time: vec4<f32>,
    fog_color_flash: vec4<f32>,
    fog_ramps: vec4<f32>,
    overlay_params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: WeatherFrame;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var depth_sampler: sampler;

struct BoltVertex {
    @location(0) block: vec3<i32>,
    @location(1) offset: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct BoltFragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world_offset: vec3<f32>,
};

@vertex
fn vertex_lightning(in: BoltVertex) -> BoltFragment {
    let relative = vec3<f32>(in.block - frame.camera_section.xyz * i32(SECTION_SIZE)) + in.offset;
    var out: BoltFragment;
    out.clip_position = frame.clip_from_relative * vec4<f32>(relative, 1.0);
    out.color = in.color;
    out.world_offset = relative - frame.camera_offset_time.xyz;
    return out;
}

@fragment
fn fragment_lightning(in: BoltFragment) -> @location(0) vec4<f32> {
    let scene_depth = depth_at(depth_tex, depth_sampler, vec2<i32>(in.clip_position.xy));
    if in.clip_position.z < scene_depth {
        discard;
    }
    let fog = fog_value(in.world_offset, frame.fog_ramps.xy, frame.fog_ramps.zw);
    let keep = 1.0 - fog;
    return in.color * keep;
}

@vertex
fn vertex_flash(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let ndc = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    return vec4<f32>(ndc, 0.0, 1.0);
}

@fragment
fn fragment_flash() -> @location(0) vec4<f32> {
    let flash = frame.fog_color_flash.a;
    return vec4<f32>(0.85, 0.90, 1.0, flash * 0.22);
}
