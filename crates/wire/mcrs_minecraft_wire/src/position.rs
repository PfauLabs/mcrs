use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use crate::{Decode, Encode, Error, Result, Sink, decode_registry_id, encode_registry_id};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct BlockStateNumber(pub u16);

impl From<BlockStateId> for BlockStateNumber {
    #[inline]
    fn from(id: BlockStateId) -> Self {
        BlockStateNumber(id.number())
    }
}

impl Encode for BlockStateNumber {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        encode_registry_id(self.0, out)
    }
}

impl Decode<'_> for BlockStateNumber {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        decode_registry_id(input).map(BlockStateNumber)
    }
}

#[derive(Clone, Copy)]
struct Part {
    axis: &'static str,
    shift: u32,
    bits: u32,
}

impl Part {
    #[inline]
    fn pack(self, value: i32) -> Result<u64> {
        let half = 1_i32 << (self.bits - 1);
        if !(-half..half).contains(&value) {
            return Err(Error::invalid(format!(
                "{} coordinate {value} does not fit in {} bits",
                self.axis, self.bits
            )));
        }
        let mask = (1_u64 << self.bits) - 1;
        Ok((i64::from(value).cast_unsigned() & mask) << self.shift)
    }

    #[inline]
    fn unpack(self, packed: u64) -> i32 {
        let above = u64::BITS - self.shift - self.bits;
        ((packed << above).cast_signed() >> (u64::BITS - self.bits)) as i32
    }
}

struct Layout {
    x: Part,
    y: Part,
    z: Part,
}

impl Layout {
    const fn new(horizontal: u32, vertical: u32) -> Self {
        Self {
            x: Part {
                axis: "x",
                shift: horizontal + vertical,
                bits: horizontal,
            },
            z: Part {
                axis: "z",
                shift: vertical,
                bits: horizontal,
            },
            y: Part {
                axis: "y",
                shift: 0,
                bits: vertical,
            },
        }
    }
}

const BLOCK: Layout = Layout::new(26, 12);
const SECTION: Layout = Layout::new(22, 20);

macro_rules! packed_positions {
    ($($position:ident: $layout:ident),+) => {$(
        impl Encode for $position {
            #[inline]
            fn encode(&self, out: &mut impl Sink) -> Result<()> {
                let packed = $layout.x.pack(self.x)?
                    | $layout.z.pack(self.z)?
                    | $layout.y.pack(self.y)?;
                packed.encode(out)
            }
        }

        impl Decode<'_> for $position {
            #[inline]
            fn decode(input: &mut &[u8]) -> Result<Self> {
                let packed = u64::decode(input)?;
                Ok(Self::new(
                    $layout.x.unpack(packed),
                    $layout.y.unpack(packed),
                    $layout.z.unpack(packed),
                ))
            }
        }
    )+};
}

packed_positions!(BlockPos: BLOCK, SectionPos: SECTION);

impl Encode for ColumnPos {
    #[inline]
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.x.encode(out)?;
        self.z.encode(out)
    }
}

impl Decode<'_> for ColumnPos {
    #[inline]
    fn decode(input: &mut &[u8]) -> Result<Self> {
        Ok(Self::new(i32::decode(input)?, i32::decode(input)?))
    }
}
