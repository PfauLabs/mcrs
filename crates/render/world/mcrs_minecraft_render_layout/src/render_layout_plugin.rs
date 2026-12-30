use bevy::prelude::*;
use bevy::shader::load_shader_library;

pub struct RenderLayoutPlugin;

impl Plugin for RenderLayoutPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/include/fields.wesl");
        load_shader_library!(app, "shaders/include/words.wesl");
        load_shader_library!(app, "shaders/include/section_layout.wesl");
        load_shader_library!(app, "shaders/include/section.wesl");
        load_shader_library!(app, "shaders/include/frame.wesl");
        load_shader_library!(app, "shaders/include/fog.wesl");
        load_shader_library!(app, "shaders/include/sky.wesl");
        load_shader_library!(app, "shaders/include/sky_layout.wesl");
        load_shader_library!(app, "shaders/include/quad.wesl");
        load_shader_library!(app, "shaders/include/quad_coverage.wesl");
        load_shader_library!(app, "shaders/include/lightmap.wesl");
        load_shader_library!(app, "shaders/include/sprites_layout.wesl");
        load_shader_library!(app, "shaders/include/terrain_layout.wesl");
        load_shader_library!(app, "shaders/include/terrain_bindings.wesl");
        load_shader_library!(app, "shaders/include/lighting.wesl");
        load_shader_library!(app, "shaders/include/surface.wesl");
        load_shader_library!(app, "shaders/include/depth.wesl");
        load_shader_library!(app, "shaders/include/cull_layout.wesl");
        load_shader_library!(app, "shaders/include/deferred.wesl");
        load_shader_library!(app, "shaders/include/reconstruct.wesl");
        load_shader_library!(app, "shaders/include/gbuffer_layout.wesl");
        load_shader_library!(app, "shaders/include/gbuffer_views_layout.wesl");
        load_shader_library!(app, "shaders/include/transparency_layout.wesl");
        load_shader_library!(app, "shaders/include/transparency.wesl");
        load_shader_library!(app, "shaders/include/hiz_layout.wesl");
        load_shader_library!(app, "shaders/include/present_layout.wesl");
        load_shader_library!(app, "shaders/include/show_layout.wesl");
        load_shader_library!(app, "shaders/include/world_text_layout.wesl");
        load_shader_library!(app, "shaders/include/block_outline_layout.wesl");
    }
}
