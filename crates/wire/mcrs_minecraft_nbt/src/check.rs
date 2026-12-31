use alloc::vec::Vec;

use crate::budget::Budget;
use crate::error::{MAX_DEPTH, ReadError};
use crate::kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID, Kind,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
use crate::payload::fixed_size;

const INDEX_KEPT_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    length_and_repeats: u32,
    inner: u32,
}

impl Slot {
    const EMPTY: Self = Self {
        length_and_repeats: 0,
        inner: 0,
    };

    #[inline]
    pub(crate) fn length(self) -> usize {
        (self.length_and_repeats >> 1) as usize
    }

    #[inline]
    pub(crate) fn key_can_repeat(self) -> bool {
        self.length_and_repeats & 1 != 0
    }

    #[inline]
    pub(crate) fn inner(self) -> usize {
        self.inner as usize
    }
}

#[derive(Debug, Default)]
pub struct Index {
    slots: Vec<Slot>,
}

impl Index {
    #[inline]
    pub(crate) fn clear(&mut self) -> &mut Vec<Slot> {
        if self.slots.capacity() > INDEX_KEPT_BYTES / size_of::<Slot>() {
            self.slots = Vec::new();
        }
        self.slots.clear();
        &mut self.slots
    }

    #[inline]
    pub(crate) fn slots(&self) -> &[Slot] {
        &self.slots
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Found<'a> {
    Key(&'a [u8]),
    Value(&'a [u8]),
    Floats {
        kind: Kind,
        left: usize,
        count: usize,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Keys {
    Distinct,
    CanRepeat,
}

#[derive(Default)]
struct Charge {
    bytes: u64,
    tags: u64,
}

struct Pass<'s, V, const INDEXED: bool> {
    bytes: u64,
    tags: u64,
    tag_limit: u64,
    deepest: u32,
    slots: &'s mut Vec<Slot>,
    visit: V,
}

#[inline]
pub(crate) fn pass<'a, const INDEXED: bool>(
    input: &'a [u8],
    kind: Kind,
    level: u32,
    budget: &mut Budget,
    slots: &mut Vec<Slot>,
    visit: impl FnMut(Found<'a>),
) -> Result<(&'a [u8], u32), ReadError> {
    let mut pass = Pass::<_, INDEXED> {
        bytes: 0,
        tags: 1,
        tag_limit: budget.tags,
        deepest: level,
        slots,
        visit,
    };
    let mut charge = Charge::default();
    let rest = pass.value(input, kind.id(), level, &mut charge)?;
    pass.add(&mut charge);
    let (Some(bytes), Some(tags)) = (
        budget.bytes.checked_sub(pass.bytes),
        budget.tags.checked_sub(pass.tags),
    ) else {
        return Err(ReadError::Budget);
    };
    *budget = Budget { bytes, tags };
    Ok((rest, pass.deepest - level))
}

#[inline]
fn byte(input: &[u8]) -> Result<(u8, &[u8]), ReadError> {
    let (&byte, rest) = input.split_first().ok_or(ReadError::UnexpectedEnd)?;
    Ok((byte, rest))
}

#[inline]
fn length(input: &[u8]) -> Result<(usize, &[u8]), ReadError> {
    let (&head, rest) = input.split_first_chunk().ok_or(ReadError::UnexpectedEnd)?;
    let length = i32::from_be_bytes(head);
    match usize::try_from(length) {
        Ok(length) => Ok((length, rest)),
        Err(_) => Err(ReadError::NegativeLength(length)),
    }
}

#[inline]
fn string(input: &[u8]) -> Result<(&[u8], &[u8]), ReadError> {
    let (&head, rest) = input.split_first_chunk().ok_or(ReadError::UnexpectedEnd)?;
    rest.split_at_checked(usize::from(u16::from_be_bytes(head)))
        .ok_or(ReadError::UnexpectedEnd)
}

#[inline]
fn scalar<'a>(input: &'a [u8], size: usize, charge: &mut Charge) -> Result<&'a [u8], ReadError> {
    let rest = input.get(size..).ok_or(ReadError::UnexpectedEnd)?;
    charge.bytes += size as u64;
    Ok(rest)
}

#[inline]
fn array<'a>(input: &'a [u8], size: usize, charge: &mut Charge) -> Result<&'a [u8], ReadError> {
    let (count, input) = length(input)?;
    let total = count.checked_mul(size).ok_or(ReadError::UnexpectedEnd)?;
    scalar(input, total, charge)
}

#[inline]
fn container_length(length: usize) -> Result<u32, ReadError> {
    match i32::try_from(length) {
        Ok(length) => Ok(length.cast_unsigned()),
        Err(_) => Err(ReadError::TooLarge),
    }
}

impl<'a, V: FnMut(Found<'a>), const INDEXED: bool> Pass<'_, V, INDEXED> {
    #[inline(always)]
    fn value(
        &mut self,
        input: &'a [u8],
        id: u8,
        level: u32,
        charge: &mut Charge,
    ) -> Result<&'a [u8], ReadError> {
        match id {
            BYTE_ID => scalar(input, 1, charge),
            SHORT_ID => scalar(input, 2, charge),
            INT_ID => scalar(input, 4, charge),
            LONG_ID => scalar(input, 8, charge),
            FLOAT_ID => {
                self.floats(input, Kind::Float, 1);
                scalar(input, 4, charge)
            }
            DOUBLE_ID => {
                self.floats(input, Kind::Double, 1);
                scalar(input, 8, charge)
            }
            BYTE_ARRAY_ID => array(input, 1, charge),
            INT_ARRAY_ID => array(input, 4, charge),
            LONG_ARRAY_ID => array(input, 8, charge),
            STRING_ID => self.text(input, charge),
            LIST_ID => {
                self.add(charge);
                self.list(input, level)
            }
            COMPOUND_ID => {
                self.add(charge);
                self.compound(input, level)
            }
            _ => Err(ReadError::UnknownKind(id)),
        }
    }

    #[inline]
    fn floats(&mut self, input: &[u8], kind: Kind, count: usize) {
        (self.visit)(Found::Floats {
            kind,
            left: input.len(),
            count,
        });
    }

    #[inline]
    fn text(&mut self, input: &'a [u8], charge: &mut Charge) -> Result<&'a [u8], ReadError> {
        let (text, rest) = string(input)?;
        charge.bytes += 2 * text.len() as u64;
        (self.visit)(Found::Value(text));
        Ok(rest)
    }

    #[inline]
    fn strings(
        &mut self,
        mut input: &'a [u8],
        count: usize,
        charge: &mut Charge,
    ) -> Result<&'a [u8], ReadError> {
        for _ in 0..count {
            input = self.text(input, charge)?;
        }
        Ok(input)
    }

    #[inline]
    fn add(&mut self, charge: &mut Charge) {
        let Charge { bytes, tags } = core::mem::take(charge);
        self.bytes += bytes;
        self.tags += tags;
    }

    #[inline]
    fn enter(&mut self, level: u32) -> Result<u32, ReadError> {
        if level >= MAX_DEPTH {
            return Err(ReadError::TooDeep);
        }
        let inside = level + 1;
        self.deepest = self.deepest.max(inside);
        Ok(inside)
    }

    #[inline]
    fn open(&mut self) -> Result<usize, ReadError> {
        let slot = self.slots.len();
        if INDEXED {
            if self.tags > self.tag_limit {
                return Err(ReadError::Budget);
            }
            self.slots.push(Slot::EMPTY);
        }
        Ok(slot)
    }

    #[inline]
    fn close(&mut self, slot: usize, length: u32, keys: Keys) {
        if !INDEXED {
            return;
        }
        let inner = self.slots.len() - slot - 1;
        if let Some(entry) = self.slots.get_mut(slot) {
            *entry = Slot {
                length_and_repeats: (length << 1) | u32::from(keys == Keys::CanRepeat),
                inner: inner as u32,
            };
        }
    }

    #[inline(never)]
    fn list(&mut self, input: &'a [u8], level: u32) -> Result<&'a [u8], ReadError> {
        let level = self.enter(level)?;
        let before = input.len();
        let (id, input) = byte(input)?;
        let (count, mut input) = length(input)?;
        let mut charge = Charge { bytes: 5, tags: 0 };
        if count == 0 {
            self.add(&mut charge);
            return Ok(input);
        }
        if id == END_ID {
            return Err(ReadError::EndList(i32::try_from(count).unwrap_or(i32::MAX)));
        }
        let kind = Kind::from_id(id).ok_or(ReadError::UnknownKind(id))?;
        if let Some(size) = fixed_size(kind) {
            let total = count.checked_mul(size).ok_or(ReadError::UnexpectedEnd)?;
            if matches!(kind, Kind::Float | Kind::Double) {
                self.floats(input, kind, count);
            }
            input = scalar(input, total, &mut charge)?;
            container_length(before - input.len())?;
            self.tags += count as u64;
        } else {
            if count > input.len() {
                return Err(ReadError::UnexpectedEnd);
            }
            self.tags += count as u64;
            let slot = self.open()?;
            if kind == Kind::String {
                input = self.strings(input, count, &mut charge)?;
            } else {
                for _ in 0..count {
                    input = self.value(input, id, level, &mut charge)?;
                }
            }
            self.close(
                slot,
                container_length(before - input.len())?,
                Keys::Distinct,
            );
        }
        charge.bytes += 4 * count as u64;
        self.add(&mut charge);
        Ok(input)
    }

    #[inline(never)]
    fn compound(&mut self, mut input: &'a [u8], level: u32) -> Result<&'a [u8], ReadError> {
        let level = self.enter(level)?;
        let before = input.len();
        let slot = self.open()?;
        let mut places = 0u128;
        let mut keys = Keys::Distinct;
        let mut charge = Charge::default();
        loop {
            let (id, rest) = byte(input)?;
            input = rest;
            charge.bytes += 1;
            if id == END_ID {
                break;
            }
            let Ok((key, rest)) = string(input) else {
                return Err(without_key(id));
            };
            charge.bytes += 2 * key.len() as u64;
            charge.tags += 1;
            if INDEXED && keys == Keys::Distinct {
                let place = place_of(key);
                if !key.is_ascii() || places & place != 0 {
                    keys = Keys::CanRepeat;
                }
                places |= place;
            }
            (self.visit)(Found::Key(key));
            input = self.value(rest, id, level, &mut charge)?;
        }
        self.close(slot, container_length(before - input.len())?, keys);
        self.add(&mut charge);
        Ok(input)
    }
}

#[cold]
fn without_key(id: u8) -> ReadError {
    match Kind::from_id(id) {
        Some(_) => ReadError::UnexpectedEnd,
        None => ReadError::UnknownKind(id),
    }
}

#[inline]
fn place_of(key: &[u8]) -> u128 {
    let word = match key.last_chunk::<4>() {
        Some(&tail) => u32::from_le_bytes(tail),
        None => key
            .iter()
            .fold(0, |word, &byte| (word << 8) | u32::from(byte)),
    };
    let mixed = word ^ (key.len() as u32) << 3;
    1 << (mixed.wrapping_mul(0x9E37_79B1) >> 25)
}
