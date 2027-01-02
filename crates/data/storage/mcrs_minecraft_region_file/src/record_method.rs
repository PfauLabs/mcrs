#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecordMethod {
    Gzip,
    Zlib,
    Uncompressed,
    Lz4,
}

impl RecordMethod {
    #[must_use]
    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            1 => Some(Self::Gzip),
            2 => Some(Self::Zlib),
            3 => Some(Self::Uncompressed),
            4 => Some(Self::Lz4),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecordCompression {
    Zlib,
    #[default]
    Lz4,
    Uncompressed,
}

impl RecordCompression {
    #[must_use]
    pub(crate) fn id(self) -> u8 {
        match self {
            Self::Zlib => 2,
            Self::Uncompressed => 3,
            Self::Lz4 => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodRecovery {
    pub stub: RecordMethod,
    pub selected: RecordMethod,
}
