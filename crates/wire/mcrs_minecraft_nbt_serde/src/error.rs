use std::{fmt, io};

use mcrs_minecraft_nbt::Error as Cause;
use mcrs_minecraft_nbt::{ReadError, WriteError};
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

pub(crate) const MISMATCH: &str = "the value does not fit its NBT form";

impl de::Error for Error {
    #[cold]
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(Box::new(Cause::custom(message)))
    }
}

impl Error {
    #[cold]
    pub(crate) fn read(error: ReadError) -> Self {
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
            ReadError::Text => Cause::Cesu8DecodingError,
            ReadError::Budget => Cause::QuotaExceeded,
        }))
    }

    #[cold]
    pub(crate) fn malformed_string() -> Self {
        Self(Box::new(Cause::Cesu8DecodingError))
    }

    #[cold]
    pub(crate) fn root_kind(id: u8) -> Self {
        Self(Box::new(Cause::NoRootCompound(id)))
    }

    #[cold]
    pub(crate) fn mismatch() -> Self {
        de::Error::custom(MISMATCH)
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SerializeError {
    #[error(transparent)]
    Write(#[from] WriteError),
    #[error("the root of the NBT must be a compound")]
    RootKind,
    #[error("the value has no NBT tag")]
    AbsentRoot,
    #[error("an NBT list cannot hold TAG_End")]
    EndInList,
    #[error("an NBT key must be a string")]
    KeyNotString,
    #[error("NBT cannot represent the value")]
    Unsupported,
    #[error("an NBT array holds an element of another kind")]
    ArrayElement,
    #[error("{0}")]
    Custom(Box<str>),
}

impl ser::Error for SerializeError {
    #[cold]
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self::Custom(message.to_string().into())
    }
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub(crate) struct Failure(Box<SerializeError>);

impl From<SerializeError> for Failure {
    #[cold]
    #[inline(never)]
    fn from(error: SerializeError) -> Self {
        Self(Box::new(error))
    }
}

impl From<WriteError> for Failure {
    #[cold]
    #[inline(never)]
    fn from(error: WriteError) -> Self {
        Self(Box::new(error.into()))
    }
}

impl From<Failure> for SerializeError {
    fn from(failure: Failure) -> Self {
        *failure.0
    }
}

impl ser::Error for Failure {
    #[cold]
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self(Box::new(ser::Error::custom(message)))
    }
}

impl From<SerializeError> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(error: SerializeError) -> Self {
        Self::invalid(match error {
            SerializeError::Write(error) => return error.into(),
            SerializeError::RootKind => "the root of the NBT must be a compound",
            SerializeError::AbsentRoot => "the value has no NBT tag",
            SerializeError::EndInList => "an NBT list cannot hold TAG_End",
            SerializeError::KeyNotString => "an NBT key must be a string",
            SerializeError::Unsupported => "NBT has no form for the value",
            SerializeError::ArrayElement => "an NBT array holds an element of another kind",
            SerializeError::Custom(_) => "the value does not fit its NBT form",
        })
    }
}

#[cold]
pub(crate) fn tree_error(error: SerializeError) -> Cause {
    match error {
        SerializeError::Write(WriteError::TooDeep) => Cause::TooDeep,
        SerializeError::Write(WriteError::TooLong { len, .. }) => Cause::LargeLength(len as usize),
        SerializeError::AbsentRoot => Cause::EndRoot,
        other => Cause::SerdeError(other.to_string()),
    }
}
