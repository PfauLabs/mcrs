use std::cell::Cell;
use std::fmt;
use std::io::{self, Cursor, Read, Seek, SeekFrom};

use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;
use mcrs_minecraft_nbt::{Error, NbtBudget, ReadError, split_wire, with_nbt_budget};
use mcrs_minecraft_nbt_serde::nbt_compress::{
    from_gzip_bytes, read_gzip_compound_tag, to_gzip_bytes_vec, write_gzip_compound_tag_to_bytes,
};
use mcrs_minecraft_nbt_serde::serializer::to_bytes;
use mcrs_minecraft_nbt_serde::{
    ArrayKind, ArrayVisitor, Refusal, WalkError, WireBytesError, encode_wire_bytes, from_bytes,
    from_bytes_unnamed, from_tag, nbt_array, nbt_byte_array, nbt_int_array, nbt_long_array,
    read_wire, to_nbt_tag,
};
use mcrs_minecraft_wire::Decode;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub(crate) type AnyTag = NbtTag;
pub(crate) type AnyCompound = NbtCompound;

pub(crate) fn hex(text: &str) -> Vec<u8> {
    unhex(&text.split_whitespace().collect::<String>())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    Truncated,
    UnknownKind,
    RootKind,
    AbsentRoot,
    NegativeLength,
    EndList,
    MalformedString,
    TooDeep,
    TooLong,
    KeyNotString,
    Unsupported,
    Rejected,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) fault: Fault,
    pub(crate) message: String,
}

fn failure(error: Error) -> Failure {
    let message = error.to_string();
    let fault = match error {
        Error::Incomplete(_) => Fault::Truncated,
        Error::UnknownTagId(_) => Fault::UnknownKind,
        Error::NoRootCompound(_) => Fault::RootKind,
        Error::EndRoot => Fault::AbsentRoot,
        Error::NegativeLength(_) => Fault::NegativeLength,
        Error::SerdeError(reason) if reason.contains("TAG_End") => Fault::EndList,
        Error::SerdeError(_) => Fault::Rejected,
        Error::Cesu8DecodingError => Fault::MalformedString,
        Error::TooDeep => Fault::TooDeep,
        Error::LargeLength(_) => Fault::TooLong,
        Error::UnsupportedType(_) => Fault::Unsupported,
        Error::QuotaExceeded => Fault::Rejected,
    };
    Failure { fault, message }
}

pub(crate) fn from_walk<T: DeserializeOwned>(mut bytes: &[u8]) -> Result<T, Failure> {
    let mut budget = mcrs_minecraft_nbt::Budget::unlimited();
    mcrs_minecraft_nbt_serde::walk_from(&mut bytes, &mut budget).map_err(|error| Failure {
        fault: walk_fault(error),
        message: error.to_string(),
    })
}

fn walk_fault(error: WalkError) -> Fault {
    match error {
        WalkError::Refused(Refusal::Read(read)) => match read {
            ReadError::UnexpectedEnd => Fault::Truncated,
            ReadError::UnknownKind(_) => Fault::UnknownKind,
            ReadError::EndRoot => Fault::AbsentRoot,
            ReadError::RootKind(_) => Fault::RootKind,
            ReadError::NegativeLength(_) => Fault::NegativeLength,
            ReadError::EndList(_) => Fault::EndList,
            ReadError::TooDeep => Fault::TooDeep,
            ReadError::TooLarge => Fault::TooLong,
            ReadError::Budget => Fault::Rejected,
        },
        WalkError::Refused(Refusal::MalformedString) => Fault::MalformedString,
        WalkError::Missing(_) | WalkError::Refused(Refusal::Mismatch | Refusal::Duplicate) => {
            Fault::Rejected
        }
    }
}

pub(crate) fn from_stream<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    from_bytes_unnamed(Cursor::new(bytes)).map_err(failure)
}

pub(crate) fn from_slice<T: DeserializeOwned>(mut bytes: &[u8]) -> Result<T, Failure> {
    read_wire(&mut bytes, |d| {
        T::deserialize(d).map_err(mcrs_minecraft_wire::Error::from)
    })
    .map_err(|error| Failure {
        fault: Fault::Rejected,
        message: error.to_string(),
    })
}

pub(crate) fn from_tree<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    from_tag(tag_of(bytes)).map_err(failure)
}

pub(crate) fn from_file<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    from_bytes(Cursor::new(bytes)).map_err(failure)
}

pub(crate) fn each_source<T: DeserializeOwned>(
    bytes: &[u8],
) -> [(&'static str, Result<T, Failure>); 4] {
    [
        ("stream", from_stream(bytes)),
        ("walk", from_walk(bytes)),
        ("slice", from_slice(bytes)),
        ("tree", from_tree(bytes)),
    ]
}

#[track_caller]
pub(crate) fn assert_reads<T: DeserializeOwned + PartialEq + fmt::Debug>(hex: &str, expected: T) {
    for (source, read) in each_source::<T>(&self::hex(hex)) {
        assert_eq!(read.as_ref(), Ok(&expected), "{source}: {hex}");
    }
}

#[track_caller]
pub(crate) fn assert_refused<T: DeserializeOwned + fmt::Debug>(hex: &str) {
    for (source, read) in each_source::<T>(&self::hex(hex)) {
        assert!(read.is_err(), "{source}: {hex} read as {read:?}");
    }
}

pub(crate) fn tag_of(bytes: &[u8]) -> AnyTag {
    AnyTag::decode(&mut &*bytes).expect("fixture bytes are a network NBT")
}

pub(crate) fn tag(hex: &str) -> AnyTag {
    tag_of(&self::hex(hex))
}

pub(crate) fn tag_of_value(value: &impl Serialize) -> AnyTag {
    to_nbt_tag(value).expect("a value with a tag")
}

fn tree_bytes(value: &impl Serialize) -> Option<Vec<u8>> {
    let tag = to_nbt_tag(value).ok()?;
    if tag == NbtTag::End {
        return None;
    }
    let mut bytes = Vec::new();
    tag.serialize(&mut WriteAdaptor::new(&mut bytes)).ok()?;
    Some(bytes)
}

#[track_caller]
pub(crate) fn written(value: &impl Serialize) -> Option<Vec<u8>> {
    let mut bytes = vec![0xAA];
    let direct = match encode_wire_bytes(value, &mut bytes) {
        Ok(()) => Some(bytes.split_off(1)),
        Err(_) => None,
    };
    assert_eq!(bytes, [0xAA], "a writer changed the bytes before its own");
    let tree = tree_bytes(value);
    assert_eq!(direct, tree, "the byte writer and the tree writer");
    direct
}

pub(crate) fn refusal(value: &impl Serialize) -> Option<Fault> {
    encode_wire_bytes(value, &mut Vec::new())
        .err()
        .map(|error| match error {
            WireBytesError::EndRoot => Fault::AbsentRoot,
            WireBytesError::EndInList => Fault::EndList,
            WireBytesError::KeyNotString => Fault::KeyNotString,
            WireBytesError::Unsupported | WireBytesError::ArrayElement => Fault::Unsupported,
            WireBytesError::TooLong => Fault::TooLong,
            _ => Fault::Rejected,
        })
}

pub(crate) fn encode_into(value: &impl Serialize, output: &mut Vec<u8>) -> bool {
    encode_wire_bytes(value, output).is_ok()
}

pub(crate) fn file_bytes(value: &impl Serialize) -> Result<Vec<u8>, Fault> {
    let mut bytes = Vec::new();
    to_bytes(value, &mut bytes).map_err(|error| failure(error).fault)?;
    Ok(bytes)
}

pub(crate) fn gzip_of(value: &impl Serialize) -> Vec<u8> {
    to_gzip_bytes_vec(value).expect("a writable value")
}

pub(crate) fn from_gzip<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    from_gzip_bytes(Cursor::new(bytes)).map_err(failure)
}

pub(crate) fn tree_from_gzip(bytes: &[u8]) -> Result<AnyCompound, Failure> {
    read_gzip_compound_tag(Cursor::new(bytes)).map_err(failure)
}

pub(crate) fn gzip_of_tree(compound: &AnyCompound) -> Vec<u8> {
    write_gzip_compound_tag_to_bytes(compound).expect("a writable compound")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OverBudget;

pub(crate) fn within_budget<R>(
    bytes: u64,
    tags: u64,
    read: impl FnOnce() -> R,
) -> Result<R, OverBudget> {
    with_nbt_budget(NbtBudget { bytes, tags }, read).map_err(|_| OverBudget)
}

pub(crate) fn within_default_budget<R>(read: impl FnOnce() -> R) -> Result<R, OverBudget> {
    let budget = NbtBudget::default();
    within_budget(budget.bytes, budget.tags, read)
}

pub(crate) fn keeps(mut bytes: &[u8]) -> bool {
    AnyTag::decode(&mut bytes).is_ok()
}

pub(crate) fn forwards(mut bytes: &[u8]) -> bool {
    split_wire(&mut bytes).is_ok()
}

#[derive(Debug, PartialEq)]
pub(crate) struct ByteArray(pub(crate) Vec<i8>);

#[derive(Debug, PartialEq)]
pub(crate) struct IntArray(pub(crate) Vec<i32>);

#[derive(Debug, PartialEq)]
pub(crate) struct LongArray(pub(crate) Vec<i64>);

impl Serialize for ByteArray {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let bytes: Vec<u8> = self.0.iter().map(|&byte| byte as u8).collect();
        nbt_byte_array(&bytes, serializer)
    }
}

impl Serialize for IntArray {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        nbt_int_array(&self.0, serializer)
    }
}

impl Serialize for LongArray {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        nbt_long_array(&self.0, serializer)
    }
}

impl<'de> Deserialize<'de> for ByteArray {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(ByteArray)
    }
}

impl<'de> Deserialize<'de> for IntArray {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(IntArray)
    }
}

impl<'de> Deserialize<'de> for LongArray {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(LongArray)
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Seen {
    Array(&'static str, Vec<u8>),
    Other(AnyTag),
}

impl<'de> Deserialize<'de> for Seen {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct See;

        impl<'de> ArrayVisitor<'de> for See {
            type Value = Seen;

            fn visit_array<E>(self, kind: ArrayKind, payload: &[u8]) -> Result<Seen, E> {
                let kind = match kind {
                    ArrayKind::Byte => "byte",
                    ArrayKind::Int => "int",
                    ArrayKind::Long => "long",
                };
                Ok(Seen::Array(kind, payload.to_vec()))
            }

            fn visit_other<D: Deserializer<'de>>(self, value: D) -> Result<Seen, D::Error> {
                Ok(Seen::Other(<AnyTag as Deserialize>::deserialize(value)?))
            }
        }

        nbt_array(deserializer, See)
    }
}

struct Counted<'a> {
    input: Cursor<&'a [u8]>,
    calls: &'a Cell<usize>,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.calls.set(self.calls.get() + 1);
        self.input.read(buf)
    }
}

impl Seek for Counted<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.calls.set(self.calls.get() + 1);
        self.input.seek(pos)
    }
}

pub(crate) fn counted<T: DeserializeOwned>(bytes: &[u8]) -> (Result<T, Failure>, usize) {
    let calls = Cell::new(0);
    let read = from_bytes(Counted {
        input: Cursor::new(bytes),
        calls: &calls,
    })
    .map_err(failure);
    (read, calls.get())
}

pub(crate) fn read_tag_unbounded(bytes: &[u8]) -> Result<AnyTag, Failure> {
    AnyTag::deserialize(&mut NbtReadHelper::new(Cursor::new(bytes))).map_err(failure)
}

pub(crate) fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = mcrs_minecraft_fixtures::workspace_root()
        .expect("the workspace root")
        .join("docs/spec/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).expect("the fixture file");
    serde_json::from_str(&text).expect("the shape of the fixture")
}
