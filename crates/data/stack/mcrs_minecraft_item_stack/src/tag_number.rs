use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Copy)]
pub(crate) enum TagNumber {
    Integer(i64),
    Float(f32),
    Double(f64),
}

impl TagNumber {
    pub(crate) fn of(tag: &NbtTag) -> Option<Self> {
        match tag {
            NbtTag::Byte(value) => Some(Self::Integer(i64::from(*value))),
            NbtTag::Short(value) => Some(Self::Integer(i64::from(*value))),
            NbtTag::Int(value) => Some(Self::Integer(i64::from(*value))),
            NbtTag::Long(value) => Some(Self::Integer(*value)),
            NbtTag::Float(value) => Some(Self::Float(*value)),
            NbtTag::Double(value) => Some(Self::Double(*value)),
            _ => None,
        }
    }

    pub(crate) fn to_int(self) -> i32 {
        match self {
            Self::Integer(value) => value as i32,
            Self::Float(value) => value as i32,
            Self::Double(value) => value as i32,
        }
    }

    pub(crate) fn is_true(self) -> bool {
        match self {
            Self::Integer(value) => value != 0,
            Self::Float(value) => value != 0.0,
            Self::Double(value) => value != 0.0,
        }
    }
}
