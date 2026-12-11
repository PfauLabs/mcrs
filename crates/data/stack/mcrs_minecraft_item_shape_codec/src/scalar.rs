#[derive(Clone, Copy)]
pub(crate) enum Scalar<'s> {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(&'s str),
}

impl<'s> Scalar<'s> {
    pub(crate) fn boolean(self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(value),
            Self::Int(value) => Some(value != 0),
            Self::Float(value) => Some(value != 0.0),
            Self::Str(_) => None,
        }
    }

    pub(crate) fn int(self) -> Option<i32> {
        match self {
            Self::Int(value) => Some(value as i32),
            Self::Float(value) => Some(value as i32),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn long(self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(value),
            Self::Float(value) => Some(value as i64),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn float(self) -> Option<f32> {
        match self {
            Self::Int(value) => Some(value as f32),
            Self::Float(value) => Some(value as f32),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn double(self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(value as f64),
            Self::Float(value) => Some(value),
            Self::Bool(_) | Self::Str(_) => None,
        }
    }

    pub(crate) fn text(self) -> Option<&'s str> {
        match self {
            Self::Str(text) => Some(text),
            Self::Bool(_) | Self::Int(_) | Self::Float(_) => None,
        }
    }
}
