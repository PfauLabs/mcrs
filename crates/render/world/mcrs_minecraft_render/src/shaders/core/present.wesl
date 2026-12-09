import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import mcrs_minecraft_render_frame::shaders::finish::to_target;
import mcrs_minecraft_render_layout::shaders::include::present_layout::world;

@fragment
fn present(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    return vec4<f32>(to_target(textureLoad(world, pixel, 0).rgb), 1.0);
}
