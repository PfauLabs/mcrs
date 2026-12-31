use serde::de::DeserializeOwned;
use std::hash::{BuildHasher, RandomState};
use std::io::Cursor;

use mcrs_minecraft_nbt::nbt_read_helper::{NbtReadHelper, get_nbt_string};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::{
    Budget, COMPOUND_ID, EncodedTag, Error, Kind, NetworkTag, ReadError, WriteError, split_wire,
    split_wire_below,
};
use mcrs_minecraft_wire::Decode;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(u32),
    Double(u64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
    Other,
}

fn fault(error: Error) -> Fault {
    match error {
        Error::Incomplete(_) => Fault::Truncated,
        Error::UnknownTagId(_) => Fault::UnknownKind,
        Error::NoRootCompound(_) => Fault::RootKind,
        Error::EndRoot => Fault::AbsentRoot,
        Error::NegativeLength(_) => Fault::NegativeLength,
        Error::SerdeError(reason) if reason.contains("TAG_End") => Fault::EndList,
        Error::Cesu8DecodingError => Fault::MalformedString,
        Error::TooDeep => Fault::TooDeep,
        Error::LargeLength(_) => Fault::TooLong,
        _ => Fault::Other,
    }
}

fn write_fault(error: WriteError) -> Fault {
    match error {
        WriteError::TooDeep => Fault::TooDeep,
        WriteError::TooLong { .. } | WriteError::TooLarge => Fault::TooLong,
        WriteError::EndTag => Fault::EndList,
        WriteError::KeyAndValue | WriteError::Length => Fault::Other,
    }
}

fn read_fault(error: ReadError) -> Fault {
    match error {
        ReadError::UnexpectedEnd => Fault::Truncated,
        ReadError::UnknownKind(_) => Fault::UnknownKind,
        ReadError::RootKind(_) => Fault::RootKind,
        ReadError::EndRoot => Fault::AbsentRoot,
        ReadError::NegativeLength(_) => Fault::NegativeLength,
        ReadError::EndList(_) => Fault::EndList,
        ReadError::TooDeep => Fault::TooDeep,
        ReadError::TooLarge => Fault::TooLong,
        ReadError::Budget => Fault::Other,
    }
}

pub(crate) fn from_crate(tag: &NbtTag) -> Tag {
    match tag {
        NbtTag::End => panic!("an End tag inside a value"),
        NbtTag::Byte(v) => Tag::Byte(*v),
        NbtTag::Short(v) => Tag::Short(*v),
        NbtTag::Int(v) => Tag::Int(*v),
        NbtTag::Long(v) => Tag::Long(*v),
        NbtTag::Float(v) => Tag::Float(v.to_bits()),
        NbtTag::Double(v) => Tag::Double(v.to_bits()),
        NbtTag::ByteArray(v) => Tag::ByteArray(v.to_vec()),
        NbtTag::String(v) => Tag::String(v.clone()),
        NbtTag::List(v) => Tag::List(v.iter().map(from_crate).collect()),
        NbtTag::Compound(v) => from_compound(v),
        NbtTag::IntArray(v) => Tag::IntArray(v.clone()),
        NbtTag::LongArray(v) => Tag::LongArray(v.clone()),
    }
}

fn from_compound(compound: &NbtCompound) -> Tag {
    Tag::Compound(
        compound
            .child_tags
            .iter()
            .map(|(key, value)| (key.clone(), from_crate(value)))
            .collect(),
    )
}

fn to_crate(tag: &Tag) -> NbtTag {
    match tag {
        Tag::Byte(v) => NbtTag::Byte(*v),
        Tag::Short(v) => NbtTag::Short(*v),
        Tag::Int(v) => NbtTag::Int(*v),
        Tag::Long(v) => NbtTag::Long(*v),
        Tag::Float(v) => NbtTag::Float(f32::from_bits(*v)),
        Tag::Double(v) => NbtTag::Double(f64::from_bits(*v)),
        Tag::ByteArray(v) => NbtTag::ByteArray(v.clone().into_boxed_slice()),
        Tag::String(v) => NbtTag::String(v.clone()),
        Tag::List(v) => NbtTag::List(v.iter().map(to_crate).collect()),
        Tag::Compound(_) => NbtTag::Compound(to_compound(tag)),
        Tag::IntArray(v) => NbtTag::IntArray(v.clone()),
        Tag::LongArray(v) => NbtTag::LongArray(v.clone()),
    }
}

fn to_compound(tag: &Tag) -> NbtCompound {
    let Tag::Compound(entries) = tag else {
        panic!("not a compound: {tag:?}");
    };
    NbtCompound {
        child_tags: entries
            .iter()
            .map(|(key, value)| (key.clone(), to_crate(value)))
            .collect(),
    }
}

pub(crate) fn read_network(input: &[u8]) -> Result<(Option<Tag>, usize), Fault> {
    let mut cursor = Cursor::new(input);
    let tag = NbtTag::deserialize(&mut NbtReadHelper::new(&mut cursor)).map_err(fault)?;
    let rest = input.len() - cursor.position() as usize;
    let tag = match tag {
        NbtTag::End => None,
        tag => Some(from_crate(&tag)),
    };
    Ok((tag, rest))
}

pub(crate) fn reads_network_compound(mut input: &[u8]) -> bool {
    NbtCompound::decode(&mut input).is_ok() && input.is_empty()
}

pub(crate) fn read_file(input: &[u8]) -> Result<(Tag, usize), Fault> {
    let mut rest = input;
    let (_, root) = EncodedTag::read_file(&mut rest, &mut Budget::unlimited()).map_err(
        |error| match error {
            ReadError::EndRoot => Fault::RootKind,
            other => read_fault(other),
        },
    )?;
    let root = root.to_tag().map_err(|_| Fault::MalformedString)?;
    Ok((from_crate(&root), rest.len()))
}

pub(crate) fn write_network(tag: &Tag) -> Result<Vec<u8>, Fault> {
    let mut bytes = Vec::new();
    to_crate(tag).write(&mut bytes).map_err(write_fault)?;
    Ok(bytes)
}

pub(crate) fn write_file(name: &str, root: &Tag) -> Result<Vec<u8>, Fault> {
    let mut bytes = Vec::new();
    to_compound(root)
        .write_file(&mut bytes, name)
        .map_err(write_fault)?;
    Ok(bytes)
}

pub(crate) fn forward(input: &[u8]) -> Option<(&[u8], usize)> {
    let mut rest = input;
    let tag = split_wire(&mut rest).ok()?;
    Some((tag, rest.len()))
}

pub(crate) fn forward_below(input: &[u8], level: u32) -> Option<(&[u8], usize)> {
    let mut rest = input;
    let tag = split_wire_below(&mut rest, level).ok()?;
    Some((tag, rest.len()))
}

pub(crate) fn forward_payload(input: &[u8], kind: u8) -> Option<(&[u8], usize)> {
    let mut rest = input;
    let tag =
        EncodedTag::read_payload(&mut rest, Kind::from_id(kind)?, 0, &mut Budget::unlimited())
            .ok()?
            .payload();
    Some((tag, rest.len()))
}

pub(crate) fn skip_file(input: &[u8]) -> Option<usize> {
    let mut cursor = Cursor::new(input);
    let mut reader = NbtReadHelper::new(&mut cursor);
    if reader.read_root_kind().ok()? != COMPOUND_ID {
        return None;
    }
    get_nbt_string(&mut reader).ok()?;
    NbtTag::skip_data(&mut reader, COMPOUND_ID).ok()?;
    let rest = input.len().checked_sub(cursor.position() as usize)?;
    Some(rest)
}

pub(crate) fn equal(left: &Tag, right: &Tag) -> bool {
    to_crate(left).eq_unordered(&to_crate(right))
}

pub(crate) fn same_hash(left: &Tag, right: &Tag) -> bool {
    let hasher = RandomState::new();
    hasher.hash_one(to_crate(left)) == hasher.hash_one(to_crate(right))
}

pub(crate) fn matches(tag: &Tag, pattern: &Tag) -> bool {
    to_crate(pattern).matches(&to_crate(tag))
}

pub(crate) fn merge(target: &Tag, source: &Tag) -> Tag {
    let mut merged = to_compound(target);
    merged.merge(&to_compound(source));
    from_compound(&merged)
}

pub(crate) fn float_from_code(value: f32) -> Tag {
    from_crate(&NbtTag::from(value))
}

pub(crate) fn double_from_code(value: f64) -> Tag {
    from_crate(&NbtTag::double(value))
}

pub(crate) fn positive_zero(mut bytes: &[u8]) -> Option<Vec<u8>> {
    let mut canonical = Vec::new();
    NetworkTag::read(&mut bytes, &mut Budget::unlimited())
        .ok()?
        .tag()
        .write_canonical(&mut canonical);
    Some(canonical)
}

pub(crate) fn fixture<T: DeserializeOwned>(name: &str) -> T {
    let path = mcrs_minecraft_fixtures::workspace_root()
        .expect("the workspace root")
        .join("docs/spec/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).expect("the fixture file");
    serde_json::from_str(&text).expect("the shape of the fixture")
}
