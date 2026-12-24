use mcrs_minecraft_data_value::whole;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Copy)]
pub(crate) enum Scalar<'s> {
    Bool(bool),
    Int(i64),
    Float(f64),
    Literal(i128),
    Decimal(f64),
    Str(&'s str),
}

impl<'s> Scalar<'s> {
    pub(crate) fn of_tag(tag: &NbtTag) -> Option<Self> {
        match tag {
            NbtTag::Byte(value) => Some(Self::Int(i64::from(*value))),
            NbtTag::Short(value) => Some(Self::Int(i64::from(*value))),
            NbtTag::Int(value) => Some(Self::Int(i64::from(*value))),
            NbtTag::Long(value) => Some(Self::Int(*value)),
            NbtTag::Float(value) => Some(Self::Float(f64::from(*value))),
            NbtTag::Double(value) => Some(Self::Float(*value)),
            _ => None,
        }
    }

    pub(crate) fn boolean(self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(value),
            Self::Int(value) => Some(value != 0),
            Self::Literal(value) => Some(value != 0),
            Self::Float(value) | Self::Decimal(value) => Some(value != 0.0),
            Self::Str(_) => None,
        }
    }

    pub(crate) fn int(self) -> Option<i32> {
        match self {
            Self::Int(value) => Some(value as i32),
            Self::Float(value) => Some(value as i32),
            Self::Literal(value) => i32::try_from(value).ok(),
            Self::Decimal(value) => i32::try_from(whole(value)?).ok(),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn colour(self) -> Option<i32> {
        let value = match self {
            Self::Literal(value) => value,
            Self::Decimal(value) => i128::from(whole(value)?),
            Self::Int(_) | Self::Float(_) | Self::Bool(_) | Self::Str(_) => return self.int(),
        };
        let range = i128::from(i32::MIN)..=i128::from(u32::MAX);
        range.contains(&value).then_some(value as i32)
    }

    pub(crate) fn long(self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(value),
            Self::Float(value) => Some(value as i64),
            Self::Literal(value) => i64::try_from(value).ok(),
            Self::Decimal(value) => whole(value),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn float(self) -> Option<f32> {
        match self {
            Self::Int(value) => Some(value as f32),
            Self::Literal(value) => Some(value as f32),
            Self::Float(value) | Self::Decimal(value) => Some(value as f32),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn double(self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(value as f64),
            Self::Literal(value) => Some(value as f64),
            Self::Float(value) | Self::Decimal(value) => Some(value),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn text(self) -> Option<&'s str> {
        match self {
            Self::Str(text) => Some(text),
            Self::Bool(_) | Self::Int(_) | Self::Float(_) | Self::Literal(_) | Self::Decimal(_) => {
                None
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum NumberSource {
    Tag,
    Json,
}

impl NumberSource {
    pub(crate) fn of(human_readable: bool) -> Self {
        if human_readable {
            Self::Json
        } else {
            Self::Tag
        }
    }

    pub(crate) fn signed<'s>(self, value: i64) -> Scalar<'s> {
        match self {
            Self::Tag => Scalar::Int(value),
            Self::Json => Scalar::Literal(i128::from(value)),
        }
    }

    pub(crate) fn unsigned<'s>(self, value: u64) -> Scalar<'s> {
        match self {
            Self::Tag => Scalar::Int(value.cast_signed()),
            Self::Json => Scalar::Literal(i128::from(value)),
        }
    }

    pub(crate) fn fractional<'s>(self, value: f64) -> Scalar<'s> {
        match self {
            Self::Tag => Scalar::Float(value),
            Self::Json => Scalar::Decimal(value),
        }
    }
}
