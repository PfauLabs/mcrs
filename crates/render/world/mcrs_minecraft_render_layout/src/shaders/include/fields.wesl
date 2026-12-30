const QUAD_X_WORD: u32 = 0u;
const QUAD_X_SHIFT: u32 = 0u;
const QUAD_X_BITS: u32 = 5u;
const QUAD_Y_WORD: u32 = 0u;
const QUAD_Y_SHIFT: u32 = 5u;
const QUAD_Y_BITS: u32 = 5u;
const QUAD_Z_WORD: u32 = 0u;
const QUAD_Z_SHIFT: u32 = 10u;
const QUAD_Z_BITS: u32 = 5u;
const QUAD_FACE_WORD: u32 = 0u;
const QUAD_FACE_SHIFT: u32 = 15u;
const QUAD_FACE_BITS: u32 = 3u;
const QUAD_W_WORD: u32 = 0u;
const QUAD_W_SHIFT: u32 = 18u;
const QUAD_W_BITS: u32 = 4u;
const QUAD_H_WORD: u32 = 0u;
const QUAD_H_SHIFT: u32 = 22u;
const QUAD_H_BITS: u32 = 4u;
const QUAD_DROP_WORD: u32 = 0u;
const QUAD_DROP_SHIFT: u32 = 26u;
const QUAD_DROP_BITS: u32 = 5u;
const QUAD_FLUID_WORD: u32 = 0u;
const QUAD_FLUID_SHIFT: u32 = 31u;
const QUAD_FLUID_BITS: u32 = 1u;
const QUAD_FACE_BASE_WORD: u32 = 1u;
const QUAD_FACE_BASE_SHIFT: u32 = 0u;
const QUAD_FACE_BASE_BITS: u32 = 16u;

const FACE_TINT_WORD: u32 = 0u;
const FACE_TINT_SHIFT: u32 = 2u;
const FACE_TINT_BITS: u32 = 14u;
const FACE_BLOCK_LIGHT_WORD: u32 = 1u;
const FACE_BLOCK_LIGHT_SHIFT: u32 = 0u;
const FACE_BLOCK_LIGHT_BITS: u32 = 24u;
const FACE_SKY_LIGHT_WORD: u32 = 2u;
const FACE_SKY_LIGHT_SHIFT: u32 = 0u;
const FACE_SKY_LIGHT_BITS: u32 = 24u;
const FACE_AO_WORD: u32 = 1u;
const FACE_AO_SHIFT: u32 = 24u;
const FACE_AO_BITS: u32 = 8u;
const FACE_AO_HIGH_WORD: u32 = 2u;
const FACE_AO_HIGH_SHIFT: u32 = 24u;
const FACE_AO_HIGH_BITS: u32 = 4u;
const FACE_FLUID_WORD: u32 = 0u;
const FACE_FLUID_SHIFT: u32 = 1u;
const FACE_FLUID_BITS: u32 = 1u;
const FACE_FLUID_SHADE_WORD: u32 = 0u;
const FACE_FLUID_SHADE_SHIFT: u32 = 0u;
const FACE_FLUID_SHADE_BITS: u32 = 1u;
const FACE_SPRITE_WORD: u32 = 0u;
const FACE_SPRITE_SHIFT: u32 = 16u;
const FACE_SPRITE_BITS: u32 = 16u;
const FACE_UV_WORD: u32 = 2u;
const FACE_UV_SHIFT: u32 = 28u;
const FACE_UV_BITS: u32 = 3u;

const MODEL_X_WORD: u32 = 0u;
const MODEL_X_SHIFT: u32 = 0u;
const MODEL_X_BITS: u32 = 10u;
const MODEL_Y_WORD: u32 = 0u;
const MODEL_Y_SHIFT: u32 = 10u;
const MODEL_Y_BITS: u32 = 10u;
const MODEL_Z_WORD: u32 = 0u;
const MODEL_Z_SHIFT: u32 = 20u;
const MODEL_Z_BITS: u32 = 10u;
const MODEL_U_WORD: u32 = 1u;
const MODEL_U_SHIFT: u32 = 0u;
const MODEL_U_BITS: u32 = 10u;
const MODEL_V_WORD: u32 = 1u;
const MODEL_V_SHIFT: u32 = 10u;
const MODEL_V_BITS: u32 = 10u;
const MODEL_TINT_WORD: u32 = 1u;
const MODEL_TINT_SHIFT: u32 = 28u;
const MODEL_TINT_BITS: u32 = 4u;
const MODEL_TINT_HIGH_WORD: u32 = 0u;
const MODEL_TINT_HIGH_SHIFT: u32 = 30u;
const MODEL_TINT_HIGH_BITS: u32 = 2u;
const MODEL_BLOCK_LIGHT_WORD: u32 = 1u;
const MODEL_BLOCK_LIGHT_SHIFT: u32 = 20u;
const MODEL_BLOCK_LIGHT_BITS: u32 = 8u;
const MODEL_SKY_LIGHT_WORD: u32 = 2u;
const MODEL_SKY_LIGHT_SHIFT: u32 = 24u;
const MODEL_SKY_LIGHT_BITS: u32 = 8u;
const MODEL_SHADE_WORD: u32 = 2u;
const MODEL_SHADE_SHIFT: u32 = 16u;
const MODEL_SHADE_BITS: u32 = 8u;
const MODEL_SPRITE_WORD: u32 = 2u;
const MODEL_SPRITE_SHIFT: u32 = 0u;
const MODEL_SPRITE_BITS: u32 = 16u;

const BOUNDS_LO_X_WORD: u32 = 0u;
const BOUNDS_LO_X_SHIFT: u32 = 0u;
const BOUNDS_LO_X_BITS: u32 = 5u;
const BOUNDS_LO_Y_WORD: u32 = 0u;
const BOUNDS_LO_Y_SHIFT: u32 = 5u;
const BOUNDS_LO_Y_BITS: u32 = 5u;
const BOUNDS_LO_Z_WORD: u32 = 0u;
const BOUNDS_LO_Z_SHIFT: u32 = 10u;
const BOUNDS_LO_Z_BITS: u32 = 5u;
const BOUNDS_HI_X_WORD: u32 = 0u;
const BOUNDS_HI_X_SHIFT: u32 = 15u;
const BOUNDS_HI_X_BITS: u32 = 5u;
const BOUNDS_HI_Y_WORD: u32 = 0u;
const BOUNDS_HI_Y_SHIFT: u32 = 20u;
const BOUNDS_HI_Y_BITS: u32 = 5u;
const BOUNDS_HI_Z_WORD: u32 = 0u;
const BOUNDS_HI_Z_SHIFT: u32 = 25u;
const BOUNDS_HI_Z_BITS: u32 = 5u;

const QUAD_WORDS: u32 = 2u;
const FACE_WORDS: u32 = 3u;
const FACE_AO_CORNER_BITS: u32 = 3u;
const FACE_LIGHT_CORNER_BITS: u32 = 6u;
const FACE_NONE: u32 = 10u;

const SECTION_SIZE: f32 = 16.0;
const MODEL_OVERHANG: f32 = 2.0;
const MODEL_STEPS: f32 = 32.0;
const FLUID_INSET: f32 = 0.001;

struct Group {
    quad_base: u32,
    quad_count: u32,
    section: u32,
    face: u32,
    bounds: u32,
}
