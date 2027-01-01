use alloc::string::String;
use core::fmt;

#[derive(Debug)]
pub enum Error {
    NoRootCompound(u8),
    EndRoot,
    UnknownTagId(u8),
    Cesu8DecodingError,
    SerdeError(String),
    UnsupportedType(String),
    Incomplete(String),
    NegativeLength(i32),
    LargeLength(usize),
    TooDeep,
    QuotaExceeded,
}

impl fmt::Display for Error {
    #[cold]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRootCompound(id) => write!(
                f,
                "The root tag of the NBT file is not a compound tag. Received tag id: {id}"
            ),
            Self::EndRoot => f.write_str("The root tag is TAG_End"),
            Self::UnknownTagId(id) => write!(f, "Encountered an unknown NBT tag id: {id}."),
            Self::Cesu8DecodingError => f.write_str("Failed to Cesu 8 Decode"),
            Self::SerdeError(message) => write!(f, "Serde error: {message}"),
            Self::UnsupportedType(name) => write!(f, "NBT doesn't support this type: {name}"),
            Self::Incomplete(cause) => write!(f, "NBT reading was cut short: {cause}"),
            Self::NegativeLength(length) => write!(f, "Negative list length: {length}"),
            Self::LargeLength(length) => write!(f, "Length too large: {length}"),
            Self::TooDeep => write!(
                f,
                "Tried to read NBT tag with too high complexity, depth > {MAX_DEPTH}"
            ),
            Self::QuotaExceeded => f.write_str("The network NBT exceeds its budget"),
        }
    }
}

impl core::error::Error for Error {}

pub const MAX_DEPTH: u32 = 512;

#[cfg(feature = "wire")]
impl From<Error> for mcrs_minecraft_wire::Error {
    fn from(error: Error) -> Self {
        Self::invalid(match error {
            Error::Incomplete(_) => return mcrs_minecraft_wire::ErrorKind::UnexpectedEnd.into(),
            Error::NoRootCompound(_) => "the NBT root tag is not a compound",
            Error::EndRoot => "the NBT root tag is TAG_End",
            Error::UnknownTagId(_) => "an unknown NBT tag id",
            Error::Cesu8DecodingError => "an NBT string is not valid modified UTF-8",
            Error::SerdeError(_) => "the value does not fit its NBT form",
            Error::UnsupportedType(_) => "NBT has no form for the value",
            Error::NegativeLength(_) => "an NBT list has a negative length",
            Error::LargeLength(_) => "an NBT length is too large",
            Error::TooDeep => "the NBT value is nested too deep",
            Error::QuotaExceeded => "the network NBT exceeds its budget",
        })
    }
}

#[cfg(feature = "serde")]
impl serde::ser::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        use alloc::string::ToString;

        Error::SerdeError(msg.to_string())
    }
}

#[cfg(feature = "serde")]
impl serde::de::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        use alloc::string::ToString;

        Error::SerdeError(msg.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    UnexpectedEnd,
    UnknownKind(u8),
    EndRoot,
    RootKind(crate::kind::Kind),
    NegativeLength(i32),
    EndList(i32),
    TooDeep,
    TooLarge,
    Budget,
    Text,
}

impl core::fmt::Display for ReadError {
    #[cold]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnexpectedEnd => f.write_str("the NBT ends too early"),
            Self::UnknownKind(id) => write!(f, "NBT has no kind {id}"),
            Self::EndRoot => f.write_str("a network NBT tag must not be TAG_End"),
            Self::RootKind(kind) => write!(f, "the root of a file NBT is a {kind:?}"),
            Self::NegativeLength(length) => write!(f, "NBT length {length} is negative"),
            Self::EndList(length) => write!(f, "a list of TAG_End has the length {length}"),
            Self::TooDeep => f.write_str("the NBT is nested too deeply"),
            Self::TooLarge => f.write_str("an NBT list or compound is too large"),
            Self::Budget => f.write_str("the NBT exceeds its budget"),
            Self::Text => MalformedString.fmt(f),
        }
    }
}

impl core::error::Error for ReadError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MalformedString;

impl core::fmt::Display for MalformedString {
    #[cold]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("an NBT string is not modified UTF-8")
    }
}

impl core::error::Error for MalformedString {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    TooLong { len: u32, max: u32 },
    TooDeep,
    TooLarge,
    KeyAndValue,
    EndTag,
    Length,
}

impl core::fmt::Display for WriteError {
    #[cold]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLong { len, max } => write!(f, "an NBT string of {len} bytes exceeds {max}"),
            Self::TooDeep => f.write_str("the NBT is nested too deeply"),
            Self::TooLarge => f.write_str("the NBT is too large"),
            Self::KeyAndValue => f.write_str("an NBT key and its value are out of order"),
            Self::EndTag => f.write_str("TAG_End is no value inside an NBT tag"),
            Self::Length => f.write_str("an NBT array is longer than it declares"),
        }
    }
}

impl core::error::Error for WriteError {}

#[cfg(feature = "wire")]
impl From<WriteError> for mcrs_minecraft_wire::Error {
    #[cold]
    fn from(error: WriteError) -> Self {
        use mcrs_minecraft_wire::ErrorKind;
        match error {
            WriteError::TooDeep => ErrorKind::TooDeep { max: MAX_DEPTH }.into(),
            WriteError::TooLong { len, max } => ErrorKind::TooLong {
                len: len as usize,
                max: max as usize,
            }
            .into(),
            WriteError::TooLarge => Self::invalid("the NBT is too large"),
            WriteError::KeyAndValue => Self::invalid("an NBT key and its value are out of order"),
            WriteError::EndTag => Self::invalid("TAG_End is no value inside an NBT tag"),
            WriteError::Length => Self::invalid("an NBT array is longer than it declares"),
        }
    }
}
