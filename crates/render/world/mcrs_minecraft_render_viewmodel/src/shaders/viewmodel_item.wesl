import mcrs_minecraft_render_layout::shaders::include::fog::{fog_mix, fog_value};
import mcrs_minecraft_render_layout::shaders::include::lightmap::lightmap_sample;
import mcrs_minecraft_render_layout::shaders::include::sprites_layout::{
    ANIMATION_WORDS, AnimationFrame, SPRITE_WORDS, STILL, SpriteEntry,
};
@if(MINIMAL) import mcrs_minecraft_render_layout::shaders::include::words::word_texel;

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

@group(1) @binding(0) var atlas0: texture_2d_array<f32>;
@group(1) @binding(1) var atlas1: texture_2d_array<f32>;
@group(1) @binding(2) var atlas2: texture_2d_array<f32>;
@group(1) @binding(3) var atlas3: texture_2d_array<f32>;
@group(1) @binding(4) var atlas_sampler: sampler;
@if(MINIMAL) @group(1) @binding(5) var animations: texture_2d_array<u32>;
@else @group(1) @binding(5) var<storage, read> animations: array<u32>;
@if(MINIMAL) @group(1) @binding(6) var sprites: texture_2d_array<u32>;
@else @group(1) @binding(6) var<storage, read> sprites: array<u32>;

@if(MINIMAL)
fn animation_word(index: u32) -> u32 {
    let at = word_texel(index);
    return textureLoad(animations, at.xy, at.z, 0).x;
}
@else
fn animation_word(index: u32) -> u32 {
    return animations[index];
}

@if(MINIMAL)
fn sprite_word(index: u32) -> u32 {
    let at = word_texel(index);
    return textureLoad(sprites, at.xy, at.z, 0).x;
}
@else
fn sprite_word(index: u32) -> u32 {
    return sprites[index];
}

fn animation_frame(animation: u32) -> AnimationFrame {
    let base = animation * ANIMATION_WORDS;
    return AnimationFrame(
        animation_word(base),
        animation_word(base + 1u),
        bitcast<f32>(animation_word(base + 2u)),
    );
}

fn sprite_entry(sprite: u32) -> SpriteEntry {
    let base = sprite * SPRITE_WORDS;
    return SpriteEntry(sprite_word(base), sprite_word(base + 1u));
}

fn sample_atlas(array: u32, uv: vec2<f32>, layer: u32) -> vec4<f32> {
    switch array {
        case 1u: { return textureSampleLevel(atlas1, atlas_sampler, uv, layer, 0.0); }
        case 2u: { return textureSampleLevel(atlas2, atlas_sampler, uv, layer, 0.0); }
        case 3u: { return textureSampleLevel(atlas3, atlas_sampler, uv, layer, 0.0); }
        default: { return textureSampleLevel(atlas0, atlas_sampler, uv, layer, 0.0); }
    }
}

fn sample_sprite(entry: SpriteEntry, uv: vec2<f32>) -> vec4<f32> {
    let array = entry.array_layer >> 16u;
    if entry.animation == STILL {
        return sample_atlas(array, uv, entry.array_layer & 0xFFFFu);
    }
    let anim = animation_frame(entry.animation);
    let color = sample_atlas(array, uv, anim.layer);
    if anim.blend == 0.0 {
        return color;
    }
    return mix(color, sample_atlas(array, uv, anim.next), anim.blend);
}

fn face_factor(normal: vec3<f32>, nether: bool) -> f32 {
    let n = normalize(normal);
    let light0 = normalize(vec3<f32>(0.2, 1.0, -0.7));
    let light1 = normalize(vec3<f32>(-0.2, select(1.0, -1.0, nether), 0.7));
    return min(1.0, (max(0.0, dot(n, light0)) + max(0.0, dot(n, light1))) * 0.6 + 0.4);
}

struct ViewmodelVertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) sprite: u32,
    @location(5) light: vec2<f32>,
};

struct WorldVertexIn {
    @location(0) block: vec3<i32>,
    @location(1) offset: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) sprite: u32,
    @location(6) light: vec2<f32>,
};

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) sprite: u32,
    @location(4) light: vec2<f32>,
    @location(5) world_offset: vec3<f32>,
};

@vertex
fn vertex_viewmodel(in: ViewmodelVertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_position = frame.clip_from_space * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.uv = in.uv;
    out.color = in.color;
    out.sprite = in.sprite;
    out.light = in.light;
    out.world_offset = vec3<f32>(0.0);
    return out;
}

@vertex
fn vertex_world(in: WorldVertexIn) -> VertexOut {
    var out: VertexOut;
    let relative = vec3<f32>(in.block - frame.section_flags.xyz * 16) + in.offset;
    out.clip_position = frame.clip_from_space * vec4<f32>(relative, 1.0);
    out.normal = in.normal;
    out.uv = in.uv;
    out.color = in.color;
    out.sprite = in.sprite;
    out.light = in.light;
    out.world_offset = relative - frame.camera_offset_fog.xyz;
    return out;
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    let entry = sprite_entry(in.sprite & 0xFFFFu);
    let texel = sample_sprite(entry, in.uv);
    let alpha = texel.a * in.color.a;
    if alpha < 0.1 {
        discard;
    }
    let shade = face_factor(in.normal, frame.light_params.w > 0.5);
    let light = lightmap_sample(lightmap_levels, lightmap_sampler, in.light.x, in.light.y);
    var rgb = clamp(texel.rgb * in.color.rgb * shade * light, vec3<f32>(0.0), vec3<f32>(1.0));
    if frame.camera_offset_fog.w > 0.5 {
        let fog = fog_value(in.world_offset, frame.fog_ramps.xy, frame.fog_ramps.zw);
        rgb = fog_mix(rgb, fog, frame.fog_color.rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
