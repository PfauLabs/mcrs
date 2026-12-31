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
        match KINDS.split_at_checked(id as usize) {
            Some((_, [kind, ..])) => *kind,
            _ => None,
        }
    }

    #[inline]
    pub const fn id(self) -> u8 {
        self as u8
    }
}

const KINDS: [Option<Kind>; 13] = [
    None,
    Some(Kind::Byte),
    Some(Kind::Short),
    Some(Kind::Int),
    Some(Kind::Long),
    Some(Kind::Float),
    Some(Kind::Double),
    Some(Kind::ByteArray),
    Some(Kind::String),
    Some(Kind::List),
    Some(Kind::Compound),
    Some(Kind::IntArray),
    Some(Kind::LongArray),
];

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
