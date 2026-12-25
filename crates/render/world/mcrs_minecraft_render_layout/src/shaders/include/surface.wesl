import mcrs_minecraft_render_layout::shaders::include::sprites_layout::STILL;
import mcrs_minecraft_render_layout::shaders::include::terrain_bindings::{animation_frame, sprite_entry};
import mcrs_minecraft_render_layout::shaders::include::terrain_layout::{
    atlas0, atlas1, atlas2, atlas3, atlas_sampler,
};

struct Surface {
    sprite: u32,
    tint: vec3<f32>,
    shade: vec3<f32>,
    uv: vec2<f32>,
    ddx: vec2<f32>,
    ddy: vec2<f32>,
};

fn sample_atlas(array: u32, uv: vec2<f32>, layer: u32, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    switch array {
        case 1u: { return textureSampleGrad(atlas1, atlas_sampler, uv, layer, ddx, ddy); }
        case 2u: { return textureSampleGrad(atlas2, atlas_sampler, uv, layer, ddx, ddy); }
        case 3u: { return textureSampleGrad(atlas3, atlas_sampler, uv, layer, ddx, ddy); }
        default: { return textureSampleGrad(atlas0, atlas_sampler, uv, layer, ddx, ddy); }
    }
}

fn sprite_color(sprite: u32, uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    let entry = sprite_entry(sprite);
    let array = entry.array_layer >> 16u;
    if (entry.animation == STILL) {
        return sample_atlas(array, uv, entry.array_layer & 0xFFFFu, ddx, ddy);
    }
    let frame = animation_frame(entry.animation);
    let color = sample_atlas(array, uv, frame.layer, ddx, ddy);
    if (frame.blend == 0.0) {
        return color;
    }
    return mix(color, sample_atlas(array, uv, frame.next, ddx, ddy), frame.blend);
}

fn tint_color(packed: u32) -> vec3<f32> {
    return vec3<f32>(
        f32((packed >> 16u) & 0xffu),
        f32((packed >> 8u) & 0xffu),
        f32(packed & 0xffu),
    ) / 255.0;
}

fn shade_surface(s: Surface) -> vec4<f32> {
    let color = sprite_color(s.sprite, s.uv, s.ddx, s.ddy);
    return vec4<f32>(color.rgb * s.tint * s.shade, color.a);
}
