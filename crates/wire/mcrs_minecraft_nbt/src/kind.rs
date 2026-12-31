#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Byte = 1,
    Short,
    Int,
    Long,
    Float,
    Double,
    ByteArray,
    String,
    List,
    Compound,
    IntArray,
    LongArray,
}

impl Kind {
    #[inline]
    pub const fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            BYTE_ID => Self::Byte,
            SHORT_ID => Self::Short,
            INT_ID => Self::Int,
            LONG_ID => Self::Long,
            FLOAT_ID => Self::Float,
            DOUBLE_ID => Self::Double,
            BYTE_ARRAY_ID => Self::ByteArray,
            STRING_ID => Self::String,
            LIST_ID => Self::List,
            COMPOUND_ID => Self::Compound,
            INT_ARRAY_ID => Self::IntArray,
            LONG_ARRAY_ID => Self::LongArray,
            _ => return None,
        })
    }

    #[inline]
    pub const fn id(self) -> u8 {
        self as u8
    }
}

pub const END_ID: u8 = 0;
pub const BYTE_ID: u8 = Kind::Byte.id();
pub const SHORT_ID: u8 = Kind::Short.id();
pub const INT_ID: u8 = Kind::Int.id();
pub const LONG_ID: u8 = Kind::Long.id();
pub const FLOAT_ID: u8 = Kind::Float.id();
pub const DOUBLE_ID: u8 = Kind::Double.id();
pub const BYTE_ARRAY_ID: u8 = Kind::ByteArray.id();
pub const STRING_ID: u8 = Kind::String.id();
pub const LIST_ID: u8 = Kind::List.id();
pub const COMPOUND_ID: u8 = Kind::Compound.id();
pub const INT_ARRAY_ID: u8 = Kind::IntArray.id();
pub const LONG_ARRAY_ID: u8 = Kind::LongArray.id();
