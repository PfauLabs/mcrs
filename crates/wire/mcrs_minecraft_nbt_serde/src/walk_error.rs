use std::{fmt, io};

use mcrs_minecraft_nbt::{Error, ReadError};
use serde::de;

#[derive(Debug)]
pub struct WalkError(Box<Error>);

const _: () = assert!(size_of::<WalkError>() <= 16);

impl WalkError {
    #[must_use]
    pub fn into_error(self) -> Error {
        *self.0
    }
}

impl fmt::Display for WalkError {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for WalkError {}

pub(crate) trait Refuse: de::Error {
    fn read(error: ReadError) -> Self;
    fn malformed_string() -> Self;

    #[cold]
    fn mismatch() -> Self {
        Self::custom("the value does not fit its NBT form")
    }
}

impl de::Error for WalkError {
    #[cold]
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(Box::new(Error::custom(message)))
    }
}

impl Refuse for WalkError {
    #[cold]
    fn read(error: ReadError) -> Self {
        Self(Box::new(match error {
            ReadError::UnexpectedEnd => Error::Incomplete(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "failed to fill whole buffer",
            )),
            ReadError::UnknownKind(id) => Error::UnknownTagId(id),
            ReadError::EndRoot => Error::EndRoot,
            ReadError::RootKind(kind) => Error::NoRootCompound(kind.id()),
            ReadError::NegativeLength(length) => Error::NegativeLength(length),
            ReadError::EndList(_) => Error::SerdeError(error.to_string()),
            ReadError::TooDeep => Error::TooDeep,
            ReadError::TooLarge => Error::LargeLength(i32::MAX as usize),
            ReadError::Budget => Error::QuotaExceeded,
        }))
    }

    #[cold]
    fn malformed_string() -> Self {
        Self(Box::new(Error::Cesu8DecodingError))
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
    fn mismatch() -> Self {
        Self
    }
}
