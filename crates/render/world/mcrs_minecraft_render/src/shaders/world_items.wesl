import mcrs_minecraft_render_format::shaders::gbuffer_encode::{GBuffer, octahedral_encode};
import mcrs_minecraft_render_layout::shaders::include::fields::SECTION_SIZE;
import mcrs_minecraft_render_layout::shaders::include::sprites_layout::{
    ANIMATION_WORDS, AnimationFrame, SPRITE_WORDS, STILL, SpriteEntry,
};
@if(MINIMAL) import mcrs_minecraft_render_layout::shaders::include::words::word_texel;

struct WorldItemsFrame {
    clip_from_relative: mat4x4<f32>,
    section: vec3<i32>,
    shade_table: u32,
    camera_offset: vec3<f32>,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> frame: WorldItemsFrame;
@group(0) @binding(1) var atlas0: texture_2d_array<f32>;
@group(0) @binding(2) var atlas1: texture_2d_array<f32>;
@group(0) @binding(3) var atlas2: texture_2d_array<f32>;
@group(0) @binding(4) var atlas3: texture_2d_array<f32>;
@group(0) @binding(5) var atlas_sampler: sampler;
@if(MINIMAL) @group(0) @binding(6) var animations: texture_2d_array<u32>;
@else @group(0) @binding(6) var<storage, read> animations: array<u32>;
@if(MINIMAL) @group(0) @binding(7) var sprites: texture_2d_array<u32>;
@else @group(0) @binding(7) var<storage, read> sprites: array<u32>;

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

fn sample_atlas(array: u32, uv: vec2<f32>, layer: u32, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    switch array {
        case 1u: { return textureSampleGrad(atlas1, atlas_sampler, uv, layer, ddx, ddy); }
        case 2u: { return textureSampleGrad(atlas2, atlas_sampler, uv, layer, ddx, ddy); }
        case 3u: { return textureSampleGrad(atlas3, atlas_sampler, uv, layer, ddx, ddy); }
        default: { return textureSampleGrad(atlas0, atlas_sampler, uv, layer, ddx, ddy); }
    }
}

fn sample_sprite(entry: SpriteEntry, uv: vec2<f32>, ddx: vec2<f32>, ddy: vec2<f32>) -> vec4<f32> {
    let array = entry.array_layer >> 16u;
    if (entry.animation == STILL) {
        return sample_atlas(array, uv, entry.array_layer & 0xFFFFu, ddx, ddy);
    }
    let anim = animation_frame(entry.animation);
    let color = sample_atlas(array, uv, anim.layer, ddx, ddy);
    if (anim.blend == 0.0) {
        return color;
    }
    return mix(color, sample_atlas(array, uv, anim.next, ddx, ddy), anim.blend);
}

const CUTOUT_ALPHA: f32 = 0.1;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) sprite_tint: u32,
    @location(4) block: vec3<i32>,
    @location(5) inst_offset: vec3<f32>,
    @location(6) spin: vec2<f32>,
    @location(7) light: vec2<f32>,
    @location(8) tints: vec4<u32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) light: vec2<f32>,
    @location(5) @interpolate(flat) sprite: u32,
}

fn rotate_y(v: vec3<f32>, cs: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(v.x * cs.x + v.z * cs.y, v.y, -v.x * cs.y + v.z * cs.x);
}

fn unpack_tint(tints: vec4<u32>, slot: u32) -> vec3<f32> {
    var packed: u32;
    switch slot {
        case 0u: { packed = tints.x; }
        case 1u: { packed = tints.y; }
        case 2u: { packed = tints.z; }
        case 3u: { packed = tints.w; }
        default: { packed = 0xFFFFFFFFu; }
    }
    return vec3<f32>(
        f32((packed >> 16u) & 0xFFu),
        f32((packed >> 8u) & 0xFFu),
        f32(packed & 0xFFu),
    ) / 255.0;
}

@vertex
fn vertex(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    let relative = vec3<f32>(in.block - frame.section * i32(SECTION_SIZE))
        + in.inst_offset
        + rotate_y(in.position, in.spin);
    out.clip = frame.clip_from_relative * vec4<f32>(relative, 1.0);
    out.world = relative;
    out.normal = rotate_y(in.normal, in.spin);
    out.uv = in.uv;
    out.color = unpack_tint(in.tints, in.sprite_tint >> 16u);
    out.light = in.light;
    out.sprite = in.sprite_tint & 0xFFFFu;
    return out;
}

const SHADE_TABLE_NETHER: u32 = 1u;

fn face_factor(normal: vec3<f32>, shade_table: u32) -> f32 {
    let light0 = normalize(vec3<f32>(0.2, 1.0, -0.7));
    let light1 = normalize(vec3<f32>(-0.2, select(1.0, -1.0, shade_table == SHADE_TABLE_NETHER), 0.7));
    return min(1.0, (max(0.0, dot(normal, light0)) + max(0.0, dot(normal, light1))) * 0.6 + 0.4);
}

@fragment
fn fragment(in: VertexOut) -> GBuffer {
    let ddx = dpdx(in.uv);
    let ddy = dpdy(in.uv);
    let texel = sample_sprite(sprite_entry(in.sprite), in.uv, ddx, ddy);
    if (texel.a < CUTOUT_ALPHA) {
        discard;
    }
    let n = normalize(in.normal);
    let m = select(n, -n, dot(n, frame.camera_offset - in.world) < 0.0);
    let colour = texel.rgb * in.color * face_factor(m, frame.shade_table);
    var out: GBuffer;
    out.albedo_ao = vec4<f32>(colour, 1.0);
    out.normal_motion = vec4<f32>(octahedral_encode(m), 0.0, 0.0);
    out.light = vec4<f32>(0.0, in.light.x, in.light.y, 0.0);
    return out;
}
