use std::fmt;

use mcrs_minecraft_nbt::ReadError;
use serde::de;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Read(ReadError),
    MalformedString,
    Mismatch,
    Duplicate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkError {
    Missing(&'static str),
    Refused(Refusal),
}

const _: () = assert!(size_of::<WalkError>() <= 16);

impl fmt::Display for WalkError {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(field) => write!(f, "the NBT has no field {field}"),
            Self::Refused(Refusal::Read(error)) => error.fmt(f),
            Self::Refused(Refusal::MalformedString) => {
                f.write_str("an NBT string is not modified UTF-8")
            }
            Self::Refused(Refusal::Mismatch) => f.write_str("the value does not fit its NBT form"),
            Self::Refused(Refusal::Duplicate) => f.write_str("an NBT field is repeated"),
        }
    }
}

impl std::error::Error for WalkError {}

impl de::Error for WalkError {
    #[cold]
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self::Refused(Refusal::Mismatch)
    }

    #[cold]
    fn invalid_type(_: de::Unexpected<'_>, _: &dyn de::Expected) -> Self {
        Self::Refused(Refusal::Mismatch)
    }

    #[cold]
    fn invalid_value(_: de::Unexpected<'_>, _: &dyn de::Expected) -> Self {
        Self::Refused(Refusal::Mismatch)
    }

    #[cold]
    fn invalid_length(_: usize, _: &dyn de::Expected) -> Self {
        Self::Refused(Refusal::Mismatch)
    }

    #[cold]
    fn unknown_variant(_: &str, _: &'static [&'static str]) -> Self {
        Self::Refused(Refusal::Mismatch)
    }

    #[cold]
    fn unknown_field(_: &str, _: &'static [&'static str]) -> Self {
        Self::Refused(Refusal::Mismatch)
    }

    #[cold]
    fn missing_field(field: &'static str) -> Self {
        Self::Missing(field)
    }

    #[cold]
    fn duplicate_field(_: &'static str) -> Self {
        Self::Refused(Refusal::Duplicate)
    }
}
