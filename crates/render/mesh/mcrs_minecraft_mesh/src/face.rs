use mcrs_minecraft_mesh_block::smooth_light::VertexLight;
use mcrs_minecraft_mesh_format::pack::{
    FACE_AO, FACE_AO_CORNER_BITS, FACE_AO_HIGH, FACE_BLOCK_LIGHT, FACE_LIGHT_CORNER_BITS,
    FACE_SKY_LIGHT, FACE_WORDS, Value,
};
use mcrs_minecraft_mesh_format::tint::Tint;

pub(super) const PASS_KEY_BITS: u8 = 2;
pub(super) const FLUID_KEY: u8 = 1 << 7;

pub(super) struct Face {
    pub(super) key: u8,
    pub(super) tint: Tint,
    pub(super) tint_at: [i32; 3],
    pub(super) words: [u32; FACE_WORDS],
}

fn quarter(level: u8) -> Value<FACE_LIGHT_CORNER_BITS> {
    debug_assert_eq!(
        level % 4,
        0,
        "a face that spans its cell sums four whole levels, so {level} is a multiple of 4"
    );
    Value::saturating(u32::from(level / 4))
}

pub(super) fn set_corners(
    words: &mut [u32; FACE_WORDS],
    ao: [Value<FACE_AO_CORNER_BITS>; 4],
    light: [VertexLight; 4],
) {
    let codes = Value::<{ 4 * FACE_AO_CORNER_BITS }>::of_corners(ao).get();
    FACE_AO.set(words, Value::low_bits_of(codes));
    FACE_AO_HIGH.set(words, Value::low_bits_of(codes >> FACE_AO.bits()));
    FACE_BLOCK_LIGHT.set(
        words,
        Value::of_corners(light.map(|light| quarter(light.block))),
    );
    FACE_SKY_LIGHT.set(
        words,
        Value::of_corners(light.map(|light| quarter(light.sky))),
    );
}
