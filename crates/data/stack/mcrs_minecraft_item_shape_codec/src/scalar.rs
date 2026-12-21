use mcrs_minecraft_nbt::nbt_tag::NbtTag;

#[derive(Clone, Copy)]
pub(crate) enum Scalar<'s> {
    Bool(bool),
    Int(i64),
    Float(f64),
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
            Self::Float(value) | Self::Decimal(value) => Some(value != 0.0),
            Self::Str(_) => None,
        }
    }

    pub(crate) fn int(self) -> Option<i32> {
        match self {
            Self::Int(value) => Some(value as i32),
            Self::Float(value) => Some(value as i32),
            Self::Decimal(value) => Some(whole(value).map_or(value as i32, |whole| whole as i32)),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn long(self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(value),
            Self::Float(value) => Some(value as i64),
            Self::Decimal(value) => Some(whole(value).map_or(value as i64, |whole| whole as i64)),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn float(self) -> Option<f32> {
        match self {
            Self::Int(value) => Some(value as f32),
            Self::Float(value) | Self::Decimal(value) => Some(value as f32),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn double(self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(value as f64),
            Self::Float(value) | Self::Decimal(value) => Some(value),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn text(self) -> Option<&'s str> {
        match self {
            Self::Str(text) => Some(text),
            Self::Bool(_) | Self::Int(_) | Self::Float(_) | Self::Decimal(_) => None,
        }
    }
}

const WRAP_LIMIT: f64 = 18_446_744_073_709_551_616.0;

fn whole(value: f64) -> Option<i128> {
    let whole = value.trunc();
    (whole.abs() < WRAP_LIMIT).then_some(whole as i128)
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

    pub(crate) fn fractional<'s>(self, value: f64) -> Scalar<'s> {
        match self {
            Self::Tag => Scalar::Float(value),
            Self::Json => Scalar::Decimal(value),
        }
    }
}
