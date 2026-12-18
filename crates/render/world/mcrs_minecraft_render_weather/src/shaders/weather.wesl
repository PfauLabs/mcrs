import mcrs_minecraft_render_frame::shaders::finish::from_target;
import mcrs_minecraft_render_layout::shaders::include::depth::depth_at;
import mcrs_minecraft_render_layout::shaders::include::fields::SECTION_SIZE;
import mcrs_minecraft_render_layout::shaders::include::fog::{fog_mix, fog_value};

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

@group(1) @binding(0) var weather_tex: texture_2d<f32>;
@group(1) @binding(1) var weather_sampler: sampler;

struct PrecipVertex {
    @location(0) block: vec3<i32>,
    @location(1) offset: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct PrecipFragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world_offset: vec3<f32>,
};

@vertex
fn vertex_precip(in: PrecipVertex) -> PrecipFragment {
    let relative = vec3<f32>(in.block - frame.camera_section.xyz * i32(SECTION_SIZE)) + in.offset;
    var out: PrecipFragment;
    out.clip_position = frame.clip_from_relative * vec4<f32>(relative, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.world_offset = relative - frame.camera_offset_time.xyz;
    return out;
}

@fragment
fn fragment_precip(in: PrecipFragment) -> @location(0) vec4<f32> {
    let scene_depth = depth_at(depth_tex, depth_sampler, vec2<i32>(in.clip_position.xy));
    if in.clip_position.z < scene_depth {
        discard;
    }
    let texel = textureSampleLevel(weather_tex, weather_sampler, in.uv, 0.0);
    let alpha = texel.a * in.color.a;
    if alpha < 0.01 {
        discard;
    }
    let base_rgb = from_target(texel.rgb) * in.color.rgb;
    let fog = fog_value(in.world_offset, frame.fog_ramps.xy, frame.fog_ramps.zw);
    let fogged = fog_mix(base_rgb, fog, frame.fog_color_flash.rgb);
    return vec4<f32>(fogged, alpha);
}

struct FullscreenFragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex_underwater(@builtin(vertex_index) index: u32) -> FullscreenFragment {
    let ndc = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: FullscreenFragment;
    out.clip_position = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    return out;
}

@fragment
fn fragment_underwater(in: FullscreenFragment) -> @location(0) vec4<f32> {
    let scrolled_uv = in.uv * 4.0 + frame.overlay_params.xy;
    let texel = textureSampleLevel(weather_tex, weather_sampler, scrolled_uv, 0.0);
    let rgb = from_target(texel.rgb);
    return vec4<f32>(rgb, frame.overlay_params.z);
}
