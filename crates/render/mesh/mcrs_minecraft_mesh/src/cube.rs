use mcrs_minecraft_mesh_block::smooth_light::VertexLight;
use mcrs_minecraft_mesh_format::pack::{
    FACE_AO, FACE_AO_CORNER_BITS, FACE_AO_HIGH, FACE_BLOCK_LIGHT, FACE_LIGHT_CORNER_BITS,
    FACE_SKY_LIGHT, FACE_WORDS,
};

pub(super) fn set_corners(words: &mut [u32; FACE_WORDS], ao: [u32; 4], light: [VertexLight; 4]) {
    let mut codes = 0u64;
    let mut block = 0u64;
    let mut sky = 0u64;
    for (corner, (ao, light)) in ao.into_iter().zip(light).enumerate() {
        let quarter = |value: u8| {
            debug_assert_eq!(
                value % 4,
                0,
                "a face that spans its cell sums four whole levels, so {value} is a multiple of 4"
            );
            u64::from(value / 4)
        };
        codes |= u64::from(ao) << (corner as u32 * FACE_AO_CORNER_BITS);
        block |= quarter(light.block) << (corner as u32 * FACE_LIGHT_CORNER_BITS);
        sky |= quarter(light.sky) << (corner as u32 * FACE_LIGHT_CORNER_BITS);
    }
    FACE_AO.set(words, codes & FACE_AO.max());
    FACE_AO_HIGH.set(words, codes >> FACE_AO.bits);
    FACE_BLOCK_LIGHT.set(words, block);
    FACE_SKY_LIGHT.set(words, sky);
}
