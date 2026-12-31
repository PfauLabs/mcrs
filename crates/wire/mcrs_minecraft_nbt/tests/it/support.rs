use serde::de::DeserializeOwned;
use std::hash::{BuildHasher, RandomState};

use mcrs_minecraft_nbt::{Budget, EncodedTag, Kind, NetworkTag, ReadError, WriteError};
use mcrs_minecraft_nbt::{CompoundRef, NbtCompound, NbtTag, TagRef};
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

pub(crate) fn from_crate(tag: TagRef<'_>) -> Tag {
    match tag {
        TagRef::End => panic!("an End tag inside a value"),
        TagRef::Byte(v) => Tag::Byte(v),
        TagRef::Short(v) => Tag::Short(v),
        TagRef::Int(v) => Tag::Int(v),
        TagRef::Long(v) => Tag::Long(v),
        TagRef::Float(v) => Tag::Float(v.to_bits()),
        TagRef::Double(v) => Tag::Double(v.to_bits()),
        TagRef::ByteArray(v) => Tag::ByteArray(v.to_vec()),
        TagRef::String(v) => Tag::String(v.as_str().into_owned()),
        TagRef::List(v) => Tag::List(v.iter().map(from_crate).collect()),
        TagRef::Compound(v) => from_compound(v),
        TagRef::IntArray(v) => Tag::IntArray(v.iter().collect()),
        TagRef::LongArray(v) => Tag::LongArray(v.iter().collect()),
    }
}

fn from_compound(compound: CompoundRef<'_>) -> Tag {
    Tag::Compound(
        compound
            .iter()
            .map(|(key, value)| (key.as_str().into_owned(), from_crate(value)))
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
        Tag::String(v) => NbtTag::from(v.clone()),
        Tag::List(v) => NbtTag::List(v.iter().map(to_crate).collect()),
        Tag::Compound(_) => NbtTag::Compound(to_compound(tag)),
        Tag::IntArray(v) => NbtTag::from(v.clone()),
        Tag::LongArray(v) => NbtTag::from(v.clone()),
    }
}

fn to_compound(tag: &Tag) -> NbtCompound {
    let Tag::Compound(entries) = tag else {
        panic!("not a compound: {tag:?}");
    };
    NbtCompound::from_iter(
        entries
            .iter()
            .map(|(key, value)| (key.clone(), to_crate(value))),
    )
}

pub(crate) fn read_network(input: &[u8]) -> Result<(Option<Tag>, usize), Fault> {
    let mut rest = input;
    let tag = NetworkTag::read_optional(&mut rest, &mut Budget::unlimited()).map_err(read_fault)?;
    let tag = tag
        .map(|tag| tag.tag().to_tag())
        .transpose()
        .map_err(|_| Fault::MalformedString)?;
    Ok((tag.as_ref().map(|tag| from_crate(tag.view())), rest.len()))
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
    Ok((from_crate(root.view()), rest.len()))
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
    let tag = NetworkTag::read(&mut rest, &mut Budget::unlimited())
        .ok()?
        .as_bytes();
    Some((tag, rest.len()))
}

pub(crate) fn forward_below(input: &[u8], level: u32) -> Option<(&[u8], usize)> {
    let mut rest = input;
    let tag = NetworkTag::read_below(&mut rest, level, &mut Budget::unlimited())
        .ok()?
        .as_bytes();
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
    let mut rest = input;
    EncodedTag::read_file(&mut rest, &mut Budget::unlimited()).ok()?;
    Some(rest.len())
}

pub(crate) fn equal(left: &Tag, right: &Tag) -> bool {
    to_crate(left).eq_unordered(&to_crate(right))
}

pub(crate) fn same_hash(left: &Tag, right: &Tag) -> bool {
    let hasher = RandomState::new();
    hasher.hash_one(to_crate(left)) == hasher.hash_one(to_crate(right))
}

pub(crate) fn matches(tag: &Tag, pattern: &Tag) -> bool {
    to_crate(pattern).matches(to_crate(tag).view())
}

pub(crate) fn merge(target: &Tag, source: &Tag) -> Tag {
    let mut merged = to_compound(target);
    merged.merge(&to_compound(source));
    from_compound(merged.view())
}

pub(crate) fn float_from_code(value: f32) -> Tag {
    from_crate(NbtTag::from(value).view())
}

pub(crate) fn double_from_code(value: f64) -> Tag {
    from_crate(NbtTag::double(value).view())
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
