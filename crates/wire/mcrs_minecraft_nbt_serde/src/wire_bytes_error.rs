use std::fmt;
use std::fmt::Display;

use serde::ser;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WireBytesError {
    EndRoot,
    EndInList,
    KeyNotString,
    Unsupported,
    ArrayElement,
    TooLong,
    Custom,
}

impl Display for WireBytesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::EndRoot => "the root tag is TAG_End",
            Self::EndInList => "a list cannot hold TAG_End",
            Self::KeyNotString => "a compound key is not a string",
            Self::Unsupported => "NBT has no form for the value",
            Self::ArrayElement => "an NBT array holds an element of another kind",
            Self::TooLong => "a length does not fit its NBT field",
            Self::Custom => "the value refused to serialize",
        })
    }
}

impl core::error::Error for WireBytesError {}

impl ser::Error for WireBytesError {
    fn custom<T: Display>(_message: T) -> Self {
        Self::Custom
    }
}
