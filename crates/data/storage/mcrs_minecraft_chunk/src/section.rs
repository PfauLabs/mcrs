use crate::PackedArray;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Blocks;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Biomes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct NoiseBiomes;

impl SectionKind for Blocks {
    const AXIS_BITS: u32 = 4;
    const MIN_INDIRECT_BITS: u32 = 4;
}

impl SectionKind for Biomes {
    const AXIS_BITS: u32 = 4;
    const MIN_INDIRECT_BITS: u32 = 1;
}

impl SectionKind for NoiseBiomes {
    const AXIS_BITS: u32 = 2;
    const MIN_INDIRECT_BITS: u32 = 1;
}

pub trait SectionKind {
    const AXIS_BITS: u32;
    const MIN_INDIRECT_BITS: u32;

    const SIZE: usize = 1 << Self::AXIS_BITS;
    const ENTRY_COUNT: usize = 1 << (3 * Self::AXIS_BITS);

    #[inline]
    fn index(x: usize, y: usize, z: usize) -> usize {
        (y << Self::AXIS_BITS | z) << Self::AXIS_BITS | x
    }

    #[inline]
    fn storage_bits(palette_len: usize) -> u32 {
        match PackedArray::bits_for(palette_len) {
            0 => 0,
            bits => bits.max(Self::MIN_INDIRECT_BITS),
        }
    }
}
