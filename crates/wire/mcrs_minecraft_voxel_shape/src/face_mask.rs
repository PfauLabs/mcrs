pub const FACE_RESOLUTION: usize = 32;

const MASK_WORDS: usize = FACE_RESOLUTION * FACE_RESOLUTION / 64;

pub type FaceMask = [u64; MASK_WORDS];

pub const FACE_MASK_EMPTY: FaceMask = [0; MASK_WORDS];
pub const FACE_MASK_FULL: FaceMask = [u64::MAX; MASK_WORDS];
