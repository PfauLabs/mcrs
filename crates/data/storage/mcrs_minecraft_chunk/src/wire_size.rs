pub const POSITION_BYTES: usize = size_of::<i64>();
pub const NON_AIR_COUNT_BYTES: usize = size_of::<i16>();
pub const SECTION_COUNTS_BYTES: usize = 2 * size_of::<i16>();
pub const BLOCK_ENTITY_HEADER_BYTES: usize = size_of::<u8>() + size_of::<i16>();
pub const BLOCK_EVENT_HEAD: usize = POSITION_BYTES + 2 * size_of::<u8>();
pub const LIGHT_BIT_SETS: usize = 4;
pub const BIT_SET_WORD_BYTES: usize = size_of::<u64>();
