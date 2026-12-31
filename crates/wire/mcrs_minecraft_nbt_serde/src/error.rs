use std::{fmt, io};

use mcrs_minecraft_nbt::Error as Cause;
use mcrs_minecraft_nbt::ReadError;
use serde::{de, ser};

#[derive(Debug)]
pub struct Error(Box<Cause>);

const _: () = assert!(size_of::<Error>() <= 16);

impl From<Error> for mcrs_minecraft_wire::Error {
    fn from(error: Error) -> Self {
        error.into_error().into()
    }
}

impl Error {
    #[must_use]
    pub fn into_error(self) -> Cause {
        *self.0
    }

    #[cold]
    pub(crate) fn stream(error: io::Error) -> Self {
        Self(Box::new(Cause::Incomplete(error)))
    }

    #[cold]
    pub(crate) fn past_limit(limit: usize) -> Self {
        Self(Box::new(Cause::LargeLength(limit)))
    }
}

impl fmt::Display for Error {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Error {}

pub(crate) trait Refuse: de::Error {
    fn read(error: ReadError) -> Self;
    fn malformed_string() -> Self;
    fn root_kind(id: u8) -> Self;

    #[cold]
    fn mismatch() -> Self {
        Self::custom("the value does not fit its NBT form")
    }
}

impl de::Error for Error {
    #[cold]
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(Box::new(Cause::custom(message)))
    }
}

impl Refuse for Error {
    #[cold]
    fn read(error: ReadError) -> Self {
        Self(Box::new(match error {
            ReadError::UnexpectedEnd => Cause::Incomplete(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "failed to fill whole buffer",
            )),
            ReadError::UnknownKind(id) => Cause::UnknownTagId(id),
            ReadError::EndRoot => Cause::EndRoot,
            ReadError::RootKind(kind) => Cause::NoRootCompound(kind.id()),
            ReadError::NegativeLength(length) => Cause::NegativeLength(length),
            ReadError::EndList(_) => Cause::SerdeError("a list cannot hold TAG_End".to_owned()),
            ReadError::TooDeep => Cause::TooDeep,
            ReadError::TooLarge => Cause::LargeLength(i32::MAX as usize),
            ReadError::Budget => Cause::QuotaExceeded,
        }))
    }

    #[cold]
    fn malformed_string() -> Self {
        Self(Box::new(Cause::Cesu8DecodingError))
    }

    #[cold]
    fn root_kind(id: u8) -> Self {
        Self(Box::new(Cause::NoRootCompound(id)))
    }
}

#[derive(Debug)]
pub(crate) struct Dropped;

impl fmt::Display for Dropped {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the NBT is read again for its error")
    }
}

impl std::error::Error for Dropped {}

impl de::Error for Dropped {
    #[inline]
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }
}

impl Refuse for Dropped {
    #[inline]
    fn read(_: ReadError) -> Self {
        Self
    }

    #[inline]
    fn malformed_string() -> Self {
        Self
    }

    #[inline]
    fn root_kind(_: u8) -> Self {
        Self
    }

    #[inline]
    fn mismatch() -> Self {
        Self
    }
}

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

impl WireBytesError {
    const fn reason(self) -> &'static str {
        match self {
            Self::EndRoot => "the root tag is TAG_End",
            Self::EndInList => "a list cannot hold TAG_End",
            Self::KeyNotString => "a compound key is not a string",
            Self::Unsupported => "NBT has no form for the value",
            Self::ArrayElement => "an NBT array holds an element of another kind",
            Self::TooLong => "a length does not fit its NBT field",
            Self::Custom => "the value refused to serialize",
        }
    }
}

impl fmt::Display for WireBytesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.reason())
    }
}

impl std::error::Error for WireBytesError {}

impl From<WireBytesError> for mcrs_minecraft_wire::Error {
    fn from(error: WireBytesError) -> Self {
        Self::invalid(error.reason())
    }
}

impl ser::Error for WireBytesError {
    fn custom<T: fmt::Display>(_message: T) -> Self {
        Self::Custom
    }
}
