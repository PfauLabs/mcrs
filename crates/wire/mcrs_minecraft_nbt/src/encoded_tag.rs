use alloc::vec::Vec;

use crate::budget::Budget;
use crate::check::{Found, component_charge_fits, pass};
use crate::error::{MAX_DEPTH, MalformedString, ReadError, WriteError};
use crate::kind::{END_ID, Kind};
use crate::payload::{Encoded, RARE, root_kind, take_string};
use crate::string::{StrRef, is_rare};
use crate::wire::{Output, check_level};

const NO_STRING_MOVE: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[cfg(feature = "wire")]
impl<'a> mcrs_minecraft_wire::Decode<'a> for NetworkTag<'a> {
    #[inline]
    fn decode(input: &mut &'a [u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(Self::read(input, &mut Budget::unlimited())?)
    }
}

#[cfg(feature = "wire")]
impl mcrs_minecraft_wire::Encode for NetworkTag<'_> {
    #[inline]
    fn encode(&self, out: &mut impl mcrs_minecraft_wire::Sink) -> mcrs_minecraft_wire::Result<()> {
        mcrs_minecraft_wire::Sink::put(out, self.bytes);
        Ok(())
    }
}

#[inline]
pub(crate) fn file_name<'a>(input: &mut &'a [u8]) -> Result<StrRef<'a>, ReadError> {
    match root_kind(input)? {
        Kind::Compound => StrRef::read(input),
        kind => Err(ReadError::RootKind(kind)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StringPlace {
    Key,
    Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    pub(crate) fn tree_levels(self) -> u32 {
        let (mut levels, mut rare) = (0, 0);
        let checked = self.walk(&mut Budget::unlimited(), |found| match found {
            Found::Level(level) => levels = levels.max(level),
            Found::Key(text) | Found::Value(text) if is_rare(text) => rare = RARE,
            _ => {}
        });
        match checked {
            Ok(()) => levels | rare,
            Err(_) => MAX_DEPTH | RARE,
        }
    }

    pub fn charge(self, budget: &mut Budget) -> Result<(), ReadError> {
        self.walk(budget, |_| {})
    }

    #[inline]
    pub fn component_charge_fits(self, quota: u64) -> Result<bool, MalformedString> {
        component_charge_fits(self.payload, self.kind, quota)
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

#[inline(always)]
pub(crate) fn encoded(
    out: &mut impl Output,
    encoded: &Encoded,
    kind: Kind,
    depth: u32,
) -> Result<(), WriteError> {
    let (payload, _, levels) = encoded.parts();
    if depth + (levels & !RARE) > MAX_DEPTH {
        check_level(depth + EncodedTag::from_parts(kind, payload).levels())?;
    }
    out.reserve_bytes(payload.len());
    for part in payload.chunks(NO_STRING_MOVE) {
        out.put_bytes(part);
    }
    Ok(())
}
