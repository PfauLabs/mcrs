use alloc::string::String;
use alloc::vec::Vec;

use crate::big_endian::BigEndian;
use crate::budget::Budget;
use crate::check::{Found, pass};
use crate::error::{MAX_DEPTH, MalformedString, ReadError};
use crate::kind::{END_ID, Kind};
use crate::nbt_tag::{NbtCompound, NbtTag, fold_duplicate_keys};
use crate::payload::{list_head, take_array, take_string};
use crate::string::StrRef;

#[derive(Clone, Copy, Debug)]
pub struct NetworkTag<'a> {
    bytes: &'a [u8],
    tag: EncodedTag<'a>,
}

impl<'a> NetworkTag<'a> {
    #[inline]
    pub(crate) fn from_parts(bytes: &'a [u8], tag: EncodedTag<'a>) -> Self {
        Self { bytes, tag }
    }

    #[inline]
    pub fn read(input: &mut &'a [u8], budget: &mut Budget) -> Result<Self, ReadError> {
        Self::read_below(input, 0, budget)
    }

    #[inline]
    pub fn read_optional(
        input: &mut &'a [u8],
        budget: &mut Budget,
    ) -> Result<Option<Self>, ReadError> {
        if let Some((&END_ID, rest)) = input.split_first() {
            *input = rest;
            return Ok(None);
        }
        Self::read(input, budget).map(Some)
    }

    pub fn read_below(
        input: &mut &'a [u8],
        level: u32,
        budget: &mut Budget,
    ) -> Result<Self, ReadError> {
        let start = *input;
        let mut rest = start;
        let kind = root_kind(&mut rest)?;
        let tag = EncodedTag::read_payload(&mut rest, kind, level, budget)?;
        let bytes = input
            .split_off(..start.len() - rest.len())
            .ok_or(ReadError::UnexpectedEnd)?;
        Ok(Self { bytes, tag })
    }

    pub fn read_strings(
        input: &mut &'a [u8],
        visit: impl FnMut(StringPlace, StrRef<'a>),
    ) -> Result<Self, ReadError> {
        let start = *input;
        let mut rest = start;
        let kind = root_kind(&mut rest)?;
        let payload = rest;
        let rest = pass::<false>(
            payload,
            kind,
            0,
            &mut Budget::unlimited(),
            &mut Vec::new(),
            strings(visit),
        )?;
        let bytes = input
            .split_off(..start.len() - rest.len())
            .ok_or(ReadError::UnexpectedEnd)?;
        let payload = payload
            .get(..payload.len() - rest.len())
            .ok_or(ReadError::UnexpectedEnd)?;
        Ok(Self {
            bytes,
            tag: EncodedTag::from_parts(kind, payload),
        })
    }

    #[inline]
    pub fn as_bytes(self) -> &'a [u8] {
        self.bytes
    }

    #[inline]
    pub fn tag(self) -> EncodedTag<'a> {
        self.tag
    }
}

impl<'a> mcrs_minecraft_wire::Decode<'a> for NetworkTag<'a> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(Self::read(input, &mut Budget::unlimited())?)
    }
}

impl mcrs_minecraft_wire::Encode for NetworkTag<'_> {
    #[inline]
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        mcrs_minecraft_wire::Sink::put(out, self.bytes);
        Ok(())
    }
}

#[inline]
pub(crate) fn root_kind(input: &mut &[u8]) -> Result<Kind, ReadError> {
    let [id] = take_array(input).ok_or(ReadError::UnexpectedEnd)?;
    match Kind::from_id(id) {
        Some(kind) => Ok(kind),
        None if id == END_ID => Err(ReadError::EndRoot),
        None => Err(ReadError::UnknownKind(id)),
    }
}

#[inline]
pub(crate) fn file_name<'a>(input: &mut &'a [u8]) -> Result<StrRef<'a>, ReadError> {
    match root_kind(input)? {
        Kind::Compound => take_string(input)
            .map(StrRef::new)
            .ok_or(ReadError::UnexpectedEnd),
        kind => Err(ReadError::RootKind(kind)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StringPlace {
    Key,
    Value,
}

#[derive(Clone, Copy, Debug)]
pub struct EncodedTag<'a> {
    kind: Kind,
    payload: &'a [u8],
}

impl<'a> EncodedTag<'a> {
    #[inline]
    pub(crate) fn from_parts(kind: Kind, payload: &'a [u8]) -> Self {
        Self { kind, payload }
    }

    pub fn read_payload(
        input: &mut &'a [u8],
        kind: Kind,
        level: u32,
        budget: &mut Budget,
    ) -> Result<Self, ReadError> {
        let rest = pass::<false>(input, kind, level, budget, &mut Vec::new(), |_| {})?;
        let payload = input
            .split_off(..input.len() - rest.len())
            .ok_or(ReadError::UnexpectedEnd)?;
        Ok(Self { kind, payload })
    }

    pub fn read_file(
        input: &mut &'a [u8],
        budget: &mut Budget,
    ) -> Result<(StrRef<'a>, Self), ReadError> {
        let mut rest = *input;
        let name = file_name(&mut rest)?;
        let tag = Self::read_payload(&mut rest, Kind::Compound, 0, budget)?;
        *input = rest;
        Ok((name, tag))
    }

    pub fn read_file_optional(
        input: &mut &'a [u8],
        budget: &mut Budget,
    ) -> Result<Option<(StrRef<'a>, Self)>, ReadError> {
        if let Some((&END_ID, rest)) = input.split_first() {
            *input = rest;
            return Ok(None);
        }
        Self::read_file(input, budget).map(Some)
    }

    #[inline]
    pub fn kind(self) -> Kind {
        self.kind
    }

    #[inline]
    pub fn payload(self) -> &'a [u8] {
        self.payload
    }

    #[inline]
    pub fn as_str(self) -> Option<StrRef<'a>> {
        match self.kind {
            Kind::String => take_string(&mut { self.payload }).map(StrRef::new),
            _ => None,
        }
    }

    fn walk(self, budget: &mut Budget, visit: impl FnMut(Found<'a>)) -> Result<(), ReadError> {
        pass::<false>(self.payload, self.kind, 0, budget, &mut Vec::new(), visit).map(drop)
    }

    pub fn levels(self) -> u32 {
        let mut levels = 0;
        let checked = self.walk(&mut Budget::unlimited(), |found| {
            if let Found::Level(level) = found {
                levels = levels.max(level);
            }
        });
        match checked {
            Ok(()) => levels,
            Err(_) => MAX_DEPTH,
        }
    }

    pub fn charge(self, budget: &mut Budget) -> Result<(), ReadError> {
        self.walk(budget, |_| {})
    }

    pub fn visit_strings(self, visit: impl FnMut(StringPlace, StrRef<'a>)) {
        let checked = self.walk(&mut Budget::unlimited(), strings(visit));
        debug_assert!(checked.is_ok());
    }

    #[inline]
    pub fn write(self, out: &mut Vec<u8>) {
        out.reserve(1 + self.payload.len());
        out.push(self.kind.id());
        out.extend_from_slice(self.payload);
    }

    pub fn write_canonical(self, out: &mut Vec<u8>) {
        self.write(out);
        let end = out.len();
        let checked = self.walk(&mut Budget::unlimited(), |found| {
            let Found::Floats { kind, left, count } = found else {
                return;
            };
            let Some(floats) = out.get_mut(end - left..end) else {
                return;
            };
            match kind {
                Kind::Float => clear_negative_zeros::<4>(floats, count),
                _ => clear_negative_zeros::<8>(floats, count),
            }
        });
        debug_assert!(checked.is_ok());
    }

    pub fn to_tag(self) -> Result<NbtTag, MalformedString> {
        tree(&mut { self.payload }, self.kind)
    }
}

fn clear_negative_zeros<const N: usize>(bytes: &mut [u8], count: usize) {
    for value in bytes.as_chunks_mut::<N>().0.iter_mut().take(count) {
        if let [0x80, rest @ ..] = value.as_slice()
            && rest.iter().all(|&byte| byte == 0)
        {
            *value = [0; N];
        }
    }
}

#[inline]
fn strings<'a>(mut visit: impl FnMut(StringPlace, StrRef<'a>)) -> impl FnMut(Found<'a>) {
    move |found| match found {
        Found::Key(bytes) => visit(StringPlace::Key, StrRef::new(bytes)),
        Found::Value(bytes) => visit(StringPlace::Value, StrRef::new(bytes)),
        Found::Level(_) | Found::Floats { .. } => {}
    }
}

#[inline]
fn number<const N: usize>(input: &mut &[u8]) -> [u8; N] {
    take_array(input).unwrap_or([0; N])
}

#[inline]
fn count(input: &mut &[u8]) -> usize {
    usize::try_from(i32::from_be_bytes(number(input))).unwrap_or_default()
}

fn text(input: &mut &[u8]) -> Result<String, MalformedString> {
    let bytes = take_string(input).unwrap_or_default();
    Ok(StrRef::new(bytes).to_str()?.into_owned())
}

fn tree(input: &mut &[u8], kind: Kind) -> Result<NbtTag, MalformedString> {
    match kind {
        Kind::List => list(input).map(NbtTag::List),
        Kind::Compound => compound(input).map(NbtTag::Compound),
        leaf_kind => leaf(input, leaf_kind),
    }
}

#[inline(never)]
fn leaf(input: &mut &[u8], kind: Kind) -> Result<NbtTag, MalformedString> {
    Ok(match kind {
        Kind::Byte => NbtTag::Byte(i8::from_be_bytes(number(input))),
        Kind::Short => NbtTag::Short(i16::from_be_bytes(number(input))),
        Kind::Int => NbtTag::Int(i32::from_be_bytes(number(input))),
        Kind::Long => NbtTag::Long(i64::from_be_bytes(number(input))),
        Kind::Float => NbtTag::float(f32::from_be_bytes(number(input))),
        Kind::Double => NbtTag::double(f64::from_be_bytes(number(input))),
        Kind::ByteArray => NbtTag::ByteArray(elements(input, 1).into()),
        Kind::String => NbtTag::String(text(input)?),
        Kind::IntArray => {
            NbtTag::IntArray(BigEndian::<4>::new(elements(input, 4)).iter().collect())
        }
        Kind::LongArray => {
            NbtTag::LongArray(BigEndian::<8>::new(elements(input, 8)).iter().collect())
        }
        Kind::List | Kind::Compound => return tree(input, kind),
    })
}

#[inline]
fn elements<'a>(input: &mut &'a [u8], size: usize) -> &'a [u8] {
    let length = count(input).saturating_mul(size).min(input.len());
    input.split_off(..length).unwrap_or_default()
}

fn list(input: &mut &[u8]) -> Result<Vec<NbtTag>, MalformedString> {
    let (element, length) = list_head(input).unwrap_or_default();
    let Some(kind) = Kind::from_id(element) else {
        return Ok(Vec::new());
    };
    let length = usize::try_from(length).unwrap_or_default().min(input.len());
    let mut elements = Vec::with_capacity(length);
    for _ in 0..length {
        elements.push(match tree(input, kind)? {
            NbtTag::Compound(compound) => unwrapped(compound),
            value => value,
        });
    }
    Ok(elements)
}

fn unwrapped(mut compound: NbtCompound) -> NbtTag {
    if let [(key, _)] = compound.child_tags.as_slice()
        && key.is_empty()
        && let Some((_, value)) = compound.child_tags.pop()
    {
        return value;
    }
    NbtTag::Compound(compound)
}

fn compound(input: &mut &[u8]) -> Result<NbtCompound, MalformedString> {
    let mut entries = Vec::new();
    while let Some(kind) = take_array(input).and_then(|[id]| Kind::from_id(id)) {
        let key = text(input)?;
        entries.push((key, tree(input, kind)?));
    }
    let mut compound = NbtCompound::new();
    compound.child_tags = fold_duplicate_keys(entries);
    Ok(compound)
}
