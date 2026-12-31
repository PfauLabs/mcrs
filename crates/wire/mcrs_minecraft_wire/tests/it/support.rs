use std::fmt::Debug;

use mcrs_minecraft_wire::{Decode, Encode, Error, ErrorKind, Result, decode_whole};

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    UnexpectedEnd,
    TrailingBytes(usize),
    VarIntTooLong,
    NegativeLength(i32),
    TooLong { len: usize, max: usize },
    InvalidUtf8,
    UnknownTag { ty: &'static str, tag: i32 },
    Other,
}

pub type Outcome<T> = std::result::Result<T, Kind>;

fn kind_of(error: &Error) -> Kind {
    match error.kind() {
        ErrorKind::UnexpectedEnd => Kind::UnexpectedEnd,
        &ErrorKind::TrailingBytes(left) => Kind::TrailingBytes(left),
        ErrorKind::VarIntTooLong => Kind::VarIntTooLong,
        &ErrorKind::NegativeLength(len) => Kind::NegativeLength(len),
        &ErrorKind::TooLong { len, max } => Kind::TooLong { len, max },
        ErrorKind::InvalidUtf8(_) => Kind::InvalidUtf8,
        &ErrorKind::UnknownTag { ty, tag } => Kind::UnknownTag { ty, tag },
        _ => Kind::Other,
    }
}

pub fn outcome<T>(result: Result<T>) -> Outcome<T> {
    result.map_err(|error| kind_of(&error))
}

pub fn encoded<T: Encode + ?Sized>(value: &T) -> Outcome<Vec<u8>> {
    let mut bytes = Vec::new();
    outcome(value.encode(&mut bytes)).map(|()| bytes)
}

pub fn decoded<'a, T: Decode<'a>>(bytes: &'a [u8]) -> Outcome<(T, &'a [u8])> {
    let mut rest = bytes;
    outcome(T::decode(&mut rest)).map(|value| (value, rest))
}

pub fn whole<'a, T: Decode<'a>>(bytes: &'a [u8]) -> Outcome<T> {
    outcome(decode_whole(bytes))
}

pub fn round_trip<'a, T>(value: &T, bytes: &'a [u8])
where
    T: Encode + Decode<'a> + PartialEq + Debug,
{
    assert_eq!(encoded(value).as_deref(), Ok(bytes), "{value:?}");
    assert_eq!(whole::<T>(bytes).as_ref(), Ok(value), "{bytes:02x?}");
}

pub fn every_prefix_is_short<'a, T>(bytes: &'a [u8])
where
    T: Decode<'a> + PartialEq + Debug,
{
    for len in 0..bytes.len() {
        let prefix = bytes.get(..len).unwrap_or_default();
        assert_eq!(
            whole::<T>(prefix),
            Err(Kind::UnexpectedEnd),
            "{prefix:02x?}"
        );
    }
}

pub fn prefixed(len: i32, content: &[u8]) -> Vec<u8> {
    let mut bytes = encoded(&mcrs_minecraft_wire::VarInt(len)).unwrap_or_default();
    bytes.extend_from_slice(content);
    bytes
}

pub fn borrows_from(part: &[u8], whole: &[u8]) -> bool {
    let whole = whole.as_ptr_range();
    let part = part.as_ptr_range();
    whole.start <= part.start && part.end <= whole.end
}
