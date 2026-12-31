use alloc::vec::Vec;

use crate::budget::Budget;
use crate::error::{MAX_DEPTH, ReadError};
use crate::kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID, Kind,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
use crate::payload::{
    FLAT, RARE, Slot, TABLE, bare, fixed_size, shift, slot, slot_inner, slot_length, step,
    take_array, take_string,
};
use crate::string::{StrRef, glance, is_rare};

const INDEX_KEPT_BYTES: usize = 64 * 1024;

const WIDE: u32 = 8;

#[derive(Clone, Copy, Default)]
pub(crate) struct Facts {
    pub(crate) levels: u32,
    pub(crate) odd: bool,
    pub(crate) wrappers: bool,
}

const ODD: u8 = 1;
const RARE_TEXT: u8 = 2;
const SUSPECT: u64 = 1 << 63;
const EMPTY: u64 = 1;
const SPREAD: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Debug, Default)]
struct Marks {
    masks: Vec<u64>,
    fixes: Vec<u32>,
}

#[derive(Debug, Default)]
pub struct Index {
    slots: Vec<Slot>,
    marks: Marks,
}

fn emptied<T>(buffer: &mut Vec<T>) {
    if buffer.capacity() > INDEX_KEPT_BYTES / size_of::<T>() {
        *buffer = Vec::new();
    }
    buffer.clear();
}

impl Index {
    pub(crate) fn tree_pass<'a>(
        &mut self,
        input: &'a [u8],
        kind: Kind,
        budget: &mut Budget,
    ) -> Result<(&'a [u8], Facts), ReadError> {
        let Self { slots, marks } = self;
        emptied(slots);
        emptied(&mut marks.masks);
        emptied(&mut marks.fixes);
        if *budget == Budget::unlimited() {
            run::<true, false, true>(input, kind, 0, budget, slots, marks, |_| {})
        } else {
            run::<true, true, true>(input, kind, 0, budget, slots, marks, |_| {})
        }
    }

    #[inline]
    pub(crate) fn clear(&mut self) -> &mut Vec<Slot> {
        emptied(&mut self.slots);
        &mut self.slots
    }

    #[inline]
    pub(crate) fn slots(&self) -> &[Slot] {
        &self.slots
    }

    #[inline]
    pub(crate) fn fixes(&self) -> &[u32] {
        &self.marks.fixes
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Found<'a> {
    Key(&'a [u8]),
    Value(&'a [u8]),
    Level(u32),
    Floats {
        kind: Kind,
        left: usize,
        count: usize,
    },
}

const NOTHING_OPEN: u32 = 0;
const IN_COMPOUND: u32 = u32::MAX;
const LIST_OF_LISTS: u32 = 1;
const ONE_ELEMENT: u32 = 2;
const SHALLOW_PARENTS: usize = 16;
const ALL_PARENTS: usize = MAX_DEPTH as usize;
const MAX_OPEN_ELEMENTS: usize = (IN_COMPOUND / ONE_ELEMENT) as usize;

struct Pass<'a, 's, V, const INDEXED: bool, const COUNTED: bool, const TREE: bool> {
    rest: &'a [u8],
    total: usize,
    charge_beyond_input: i64,
    tags: u64,
    tag_limit: u64,
    slots: &'s mut Vec<Slot>,
    slot: usize,
    input: &'a [u8],
    marks: &'s mut Marks,
    mask: u64,
    levels: u32,
    odd: u8,
    wrappers: bool,
    visit: V,
}

#[inline(always)]
pub(crate) fn pass<'a, const INDEXED: bool>(
    input: &'a [u8],
    kind: Kind,
    level: u32,
    budget: &mut Budget,
    slots: &mut Vec<Slot>,
    visit: impl FnMut(Found<'a>),
) -> Result<&'a [u8], ReadError> {
    let marks = &mut Marks::default();
    let (rest, _) = if *budget == Budget::unlimited() {
        run::<INDEXED, false, false>(input, kind, level, budget, slots, marks, visit)?
    } else {
        run::<INDEXED, true, false>(input, kind, level, budget, slots, marks, visit)?
    };
    Ok(rest)
}

#[inline(always)]
fn run<'a, const INDEXED: bool, const COUNTED: bool, const TREE: bool>(
    input: &'a [u8],
    kind: Kind,
    level: u32,
    budget: &mut Budget,
    slots: &mut Vec<Slot>,
    marks: &mut Marks,
    visit: impl FnMut(Found<'a>),
) -> Result<(&'a [u8], Facts), ReadError> {
    let pass = Pass::<_, INDEXED, COUNTED, TREE> {
        rest: input,
        total: input.len(),
        charge_beyond_input: 0,
        tags: 1,
        tag_limit: budget.tags,
        slots,
        slot: 0,
        input,
        marks,
        mask: 0,
        levels: 0,
        odd: 0,
        wrappers: false,
        visit,
    }
    .root(kind.id(), level)?;
    let consumed = input.len() - pass.rest.len();
    if matches!(kind, Kind::List | Kind::Compound) {
        container_length(consumed)?;
    }
    let rare = if pass.odd & RARE_TEXT == 0 { 0 } else { RARE };
    let facts = Facts {
        levels: pass.levels | rare,
        odd: pass.odd & ODD != 0,
        wrappers: pass.wrappers,
    };
    if !COUNTED {
        return Ok((pass.rest, facts));
    }
    let charge = (consumed as u64).wrapping_add_signed(pass.charge_beyond_input);
    let (Some(bytes), Some(tags)) = (
        budget.bytes.checked_sub(charge),
        budget.tags.checked_sub(pass.tags),
    ) else {
        return Err(ReadError::Budget);
    };
    *budget = Budget { bytes, tags };
    Ok((pass.rest, facts))
}

#[inline(always)]
fn container_length(length: usize) -> Result<(), ReadError> {
    match i32::try_from(length) {
        Ok(_) => Ok(()),
        Err(_) => Err(ReadError::TooLarge),
    }
}

impl<'a, V: FnMut(Found<'a>), const INDEXED: bool, const COUNTED: bool, const TREE: bool>
    Pass<'a, '_, V, INDEXED, COUNTED, TREE>
{
    #[inline(always)]
    fn root(mut self, id: u8, level: u32) -> Result<Self, ReadError> {
        if matches!(id, LIST_ID | COMPOUND_ID) {
            return self.container::<SHALLOW_PARENTS>(id, level);
        }
        self.leaf(id)?;
        Ok(self)
    }

    #[inline(never)]
    fn deep_container(self, id: u8, level: u32) -> Result<Self, ReadError> {
        self.container::<ALL_PARENTS>(id, level)
    }

    #[inline(always)]
    fn container<const PARENTS: usize>(
        mut self,
        mut id: u8,
        level: u32,
    ) -> Result<Self, ReadError> {
        let mut parents = [NOTHING_OPEN; PARENTS];
        let mut depth = 0_usize;
        let mut open = NOTHING_OPEN;
        loop {
            if TREE || depth < PARENTS {
                self.enter(level, depth)?;
                let entered = if id == COMPOUND_ID {
                    self.open_slot(self.position())?;
                    Some(IN_COMPOUND)
                } else {
                    self.list()?
                };
                if let Some(entered) = entered {
                    if !TREE {
                        *parents.get_mut(depth).ok_or(ReadError::TooDeep)? = open;
                    } else if depth != 0 {
                        self.marks
                            .masks
                            .extend_from_slice(&[u64::from(open), self.mask]);
                        self.mask = 0;
                    }
                    depth += 1;
                    open = entered;
                }
            } else if PARENTS < ALL_PARENTS {
                self = self.deep_container(id, level.saturating_add(depth as u32))?;
            } else {
                return Err(ReadError::TooDeep);
            }
            id = 'child: loop {
                if open == IN_COMPOUND {
                    while let id @ BYTE_ID.. = self.byte()? {
                        self.key(id)?;
                        match id {
                            BYTE_ID => self.scalar(1)?,
                            SHORT_ID => self.scalar(2)?,
                            INT_ID => self.scalar(4)?,
                            LONG_ID => self.scalar(8)?,
                            STRING_ID => self.text()?,
                            COMPOUND_ID => break 'child COMPOUND_ID,
                            LIST_ID => break 'child LIST_ID,
                            FLOAT_ID => self.floats(Kind::Float, 4)?,
                            DOUBLE_ID => self.floats(Kind::Double, 8)?,
                            BYTE_ARRAY_ID => self.array(1)?,
                            INT_ARRAY_ID => self.array(4)?,
                            LONG_ARRAY_ID => self.array(8)?,
                            _ => return Err(ReadError::UnknownKind(id)),
                        }
                    }
                } else if open >= ONE_ELEMENT {
                    open -= ONE_ELEMENT;
                    break if open & LIST_OF_LISTS == 0 {
                        COMPOUND_ID
                    } else {
                        LIST_ID
                    };
                }
                if depth == 0 {
                    return Ok(self);
                }
                self.close_slot(open == IN_COMPOUND);
                depth -= 1;
                if TREE {
                    self.mask = self.marks.masks.pop().unwrap_or_default();
                    open = self.marks.masks.pop().unwrap_or_default() as u32;
                } else {
                    open = *parents.get(depth).ok_or(ReadError::TooDeep)?;
                }
            };
        }
    }

    #[inline(always)]
    fn key(&mut self, id: u8) -> Result<(), ReadError> {
        let Some(key) = take_string(&mut self.rest) else {
            return Err(without_key(id));
        };
        self.string_charge(key);
        if TREE {
            let (bad, word) = glance(key);
            if bad != 0 {
                self.rare_text(key)?;
            }
            let hash = word.wrapping_add(key.len() as u64).wrapping_mul(SPREAD) >> 32;
            let bit = 1_u64 << ((hash * 63) >> 32);
            if self.mask & bit != 0 {
                self.mask |= SUSPECT;
            }
            self.mask |= bit;
        }
        self.tags += 1;
        (self.visit)(Found::Key(key));
        Ok(())
    }

    #[inline(always)]
    fn position(&self) -> usize {
        self.total - self.rest.len()
    }

    #[inline(always)]
    fn enter(&mut self, level: u32, depth: usize) -> Result<(), ReadError> {
        let around = level as usize + depth;
        if around >= MAX_DEPTH as usize {
            return Err(ReadError::TooDeep);
        }
        if TREE {
            self.levels = self.levels.max(around as u32 + 1);
        }
        (self.visit)(Found::Level(around as u32 + 1));
        Ok(())
    }

    #[inline(always)]
    fn rare_text(&mut self, text: &[u8]) -> Result<(), ReadError> {
        self.odd |= RARE_TEXT | if odd_text(text)? { ODD } else { 0 };
        Ok(())
    }

    #[inline(always)]
    fn byte(&mut self) -> Result<u8, ReadError> {
        let [byte] = take_array(&mut self.rest).ok_or(ReadError::UnexpectedEnd)?;
        Ok(byte)
    }

    #[inline(always)]
    fn length(&mut self) -> Result<usize, ReadError> {
        let length =
            i32::from_be_bytes(take_array(&mut self.rest).ok_or(ReadError::UnexpectedEnd)?);
        usize::try_from(length).map_err(|_| ReadError::NegativeLength(length))
    }

    #[inline(always)]
    fn zeros(&mut self, size: usize, count: usize) {
        let Some(bytes) = self.rest.get(..size * count) else {
            return;
        };
        let found = if size == 4 {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .fold(false, |f, b| f | (u32::from_be_bytes(*b) == 1 << 31))
        } else {
            bytes
                .as_chunks::<8>()
                .0
                .iter()
                .fold(false, |f, b| f | (u64::from_be_bytes(*b) == 1 << 63))
        };
        if found {
            let at = self.position();
            let fixes = &mut self.marks.fixes;
            if size == 4 {
                fix_zeros::<4>(fixes, at, bytes);
            } else {
                fix_zeros::<8>(fixes, at, bytes);
            }
        }
    }

    #[inline(always)]
    fn scalar(&mut self, size: usize) -> Result<(), ReadError> {
        self.rest = self.rest.get(size..).ok_or(ReadError::UnexpectedEnd)?;
        Ok(())
    }

    #[inline(always)]
    fn array(&mut self, size: usize) -> Result<(), ReadError> {
        let count = self.length()?;
        let total = count.checked_mul(size).ok_or(ReadError::UnexpectedEnd)?;
        self.charge_beyond_input -= 4;
        self.scalar(total)
    }

    #[inline(always)]
    fn text(&mut self) -> Result<(), ReadError> {
        let text = take_string(&mut self.rest).ok_or(ReadError::UnexpectedEnd)?;
        self.string_charge(text);
        if TREE && is_rare(text) {
            self.rare_text(text)?;
        }
        (self.visit)(Found::Value(text));
        Ok(())
    }

    #[inline(always)]
    fn string_charge(&mut self, text: &[u8]) {
        self.charge_beyond_input += text.len() as i64 - 2;
    }

    #[inline(always)]
    fn floats(&mut self, kind: Kind, size: usize) -> Result<(), ReadError> {
        (self.visit)(Found::Floats {
            kind,
            left: self.rest.len(),
            count: 1,
        });
        if TREE {
            self.zeros(size, 1);
        }
        self.scalar(size)
    }

    #[inline(always)]
    fn leaf(&mut self, id: u8) -> Result<(), ReadError> {
        match id {
            BYTE_ID => self.scalar(1),
            SHORT_ID => self.scalar(2),
            INT_ID => self.scalar(4),
            LONG_ID => self.scalar(8),
            FLOAT_ID => self.floats(Kind::Float, 4),
            DOUBLE_ID => self.floats(Kind::Double, 8),
            BYTE_ARRAY_ID => self.array(1),
            INT_ARRAY_ID => self.array(4),
            LONG_ARRAY_ID => self.array(8),
            STRING_ID => self.text(),
            _ => Err(ReadError::UnknownKind(id)),
        }
    }

    #[inline(always)]
    fn list(&mut self) -> Result<Option<u32>, ReadError> {
        let start = self.position();
        let id = self.byte()?;
        let count = self.length()?;
        if count == 0 {
            if TREE && id != END_ID {
                self.marks.fixes.push(start as u32);
            }
            return Ok(None);
        }
        if id == END_ID {
            return Err(ReadError::EndList(i32::try_from(count).unwrap_or(i32::MAX)));
        }
        let kind = Kind::from_id(id).ok_or(ReadError::UnknownKind(id))?;
        if let Some(size) = fixed_size(kind) {
            let total = count.checked_mul(size).ok_or(ReadError::UnexpectedEnd)?;
            if matches!(kind, Kind::Float | Kind::Double) {
                (self.visit)(Found::Floats {
                    kind,
                    left: self.rest.len(),
                    count,
                });
                if TREE {
                    self.zeros(size, count);
                }
            }
            self.scalar(total)?;
            self.tags += count as u64;
            self.charge_beyond_input += 4 * count as i64;
            return Ok(None);
        }
        if count > self.rest.len() {
            return Err(ReadError::UnexpectedEnd);
        }
        self.tags += count as u64;
        self.charge_beyond_input += 4 * count as i64;
        let of_lists = match kind {
            Kind::List => true,
            Kind::Compound => false,
            Kind::String => {
                self.within_tag_limit()?;
                for _ in 0..count {
                    self.text()?;
                }
                self.leaf_slot(start);
                return Ok(None);
            }
            _ => {
                self.within_tag_limit()?;
                for _ in 0..count {
                    self.leaf(id)?;
                }
                self.leaf_slot(start);
                return Ok(None);
            }
        };
        if count >= MAX_OPEN_ELEMENTS {
            return Err(ReadError::TooLarge);
        }
        self.open_slot(start)?;
        Ok(Some(count as u32 * ONE_ELEMENT + u32::from(of_lists)))
    }

    #[inline(always)]
    fn within_tag_limit(&self) -> Result<(), ReadError> {
        if INDEXED && COUNTED && self.tags > self.tag_limit {
            Err(ReadError::Budget)
        } else {
            Ok(())
        }
    }

    #[inline(always)]
    fn leaf_slot(&mut self, start: usize) {
        if INDEXED {
            self.slots.push(slot((self.position() - start) as u32, 0));
        }
    }

    #[inline(always)]
    fn open_slot(&mut self, start: usize) -> Result<(), ReadError> {
        self.within_tag_limit()?;
        if INDEXED {
            let parent = self.slot as u32;
            self.slot = self.slots.len();
            self.slots.push(slot(start as u32, parent));
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn starts_with_empty_key(&self) -> bool {
        let start = self.slots.get(self.slot).map_or(0, |s| slot_length(*s));
        matches!(self.input.get(start..), Some([_, 0, 0, ..]))
    }

    #[inline(never)]
    fn table(&mut self, compound: bool) {
        let Some(&own) = self.slots.get(self.slot) else {
            return;
        };
        let first = self.slot + 1;
        let payload = self
            .input
            .get(slot_length(own)..self.position())
            .unwrap_or_default();
        let count = self.slots.len();
        self.slots.push(Slot::default());
        if compound {
            let mut at = first;
            let mut rest = payload;
            let kept = self.marks.masks.len();
            let mut lane = 0;
            while let Some((key, size, own)) =
                step(rest, self.slots.get(at..count).unwrap_or_default())
            {
                self.slots.push(slot(
                    (payload.len() - rest.len()) as u32,
                    (at - first) as u32,
                ));
                if lane == 0 {
                    self.marks.masks.push(0);
                }
                if let Some(word) = self.marks.masks.last_mut() {
                    *word |= key_tag(key) << lane;
                }
                lane = (lane + 16) % 64;
                at += own;
                rest = rest.get(size..).unwrap_or_default();
            }
            let masks = self.marks.masks.get(kept..).unwrap_or_default();
            self.slots
                .extend(masks.iter().map(|mask| mask.to_le_bytes()));
            self.marks.masks.truncate(kept);
        } else {
            let elements = payload
                .first_chunk::<5>()
                .map_or(0, |&[_, a, b, c, d]| u32::from_be_bytes([a, b, c, d]))
                as usize;
            let mut offset = 5_u32;
            if elements < WIDE as usize || payload.first() != Some(&COMPOUND_ID) {
                self.slots.truncate(count);
                return;
            }
            if elements == count - first {
                self.slots.reserve(elements / FLAT + 2);
                for from in (first..count).step_by(FLAT) {
                    self.slots.push(slot(offset, 0));
                    offset += self
                        .slots
                        .get(from..(from + FLAT).min(count))
                        .unwrap_or_default()
                        .iter()
                        .fold(0, |n, s| n + slot_length(*s) as u32);
                }
            } else {
                let mut at = first;
                for _ in 0..elements {
                    let Some(&child) = self.slots.get(at) else {
                        self.slots.truncate(count);
                        return;
                    };
                    self.slots.push(slot(offset, (at - first) as u32));
                    offset += slot_length(child) as u32;
                    at += 1 + slot_inner(child);
                }
            }
        }
        let size = self.slots.len() - count;
        if let Some(head) = self.slots.get_mut(count) {
            *head = slot(TABLE | size as u32, 0);
        }
        let kept = self.marks.masks.len();
        let table = self.slots.get(count..).unwrap_or_default();
        let words = table.iter().map(|slot| u64::from_le_bytes(*slot));
        self.marks.masks.extend(words);
        let own = self.slots.get_mut(first..).unwrap_or_default();
        shift(own.as_flattened_mut(), 0..(count - first) * 8, size * 8);
        let moved = self.marks.masks.get(kept..).unwrap_or_default();
        for (to, word) in own.iter_mut().zip(moved) {
            *to = word.to_le_bytes();
        }
        self.marks.masks.truncate(kept);
    }

    #[inline(always)]
    fn close_slot(&mut self, compound: bool) {
        if !INDEXED {
            return;
        }
        if TREE {
            if self.mask & EMPTY != 0 {
                self.wrappers |= self.starts_with_empty_key();
            }
            let wide = if compound {
                self.mask.count_ones() >= WIDE
            } else {
                self.slots.len() - self.slot > WIDE as usize
            };
            if wide {
                self.table(compound);
            }
        }
        let inner = (self.slots.len() - self.slot - 1) as u32;
        let end = self.position() as u32;
        let at = self.slot;
        if let Some(entry) = self.slots.get_mut(at) {
            let start = slot_length(*entry);
            self.slot = slot_inner(*entry);
            *entry = slot(end.wrapping_sub(start as u32), inner);
            if TREE && self.mask & SUSPECT != 0 {
                let repeated = repeats(
                    self.input.get(start..end as usize).unwrap_or_default(),
                    self.slots.get(at + 1..).unwrap_or_default(),
                );
                self.odd |= if repeated { ODD } else { 0 };
            }
        }
    }
}

#[cold]
fn without_key(id: u8) -> ReadError {
    match Kind::from_id(id) {
        Some(_) => ReadError::UnexpectedEnd,
        None => ReadError::UnknownKind(id),
    }
}

#[cold]
#[inline(never)]
fn fix_zeros<const N: usize>(fixes: &mut Vec<u32>, at: usize, bytes: &[u8]) {
    for (i, b) in bytes.as_chunks::<N>().0.iter().enumerate() {
        if let Some((0x80, rest)) = b.split_first()
            && rest.iter().all(|b| *b == 0)
        {
            fixes.push((at + i * N) as u32);
        }
    }
}

#[cold]
#[inline(never)]
fn odd_text(text: &[u8]) -> Result<bool, ReadError> {
    let mut rest = text;
    loop {
        let run = rest.utf8_chunks().next().map_or(0, |c| c.valid().len());
        let (run, after) = rest.split_at_checked(run).unwrap_or_default();
        if !run
            .iter()
            .fold(true, |good, b| good & (b.wrapping_sub(1) < 0xEF))
        {
            break;
        }
        rest = match after {
            [] => return Ok(false),
            [0xC0, 0x80, tail @ ..] => tail,
            [
                0xED,
                0xA0..=0xAF,
                0x80..=0xBF,
                0xED,
                0xB0..=0xBF,
                0x80..=0xBF,
                tail @ ..,
            ] => tail,
            _ => break,
        };
    }
    StrRef::new(text)
        .to_str()
        .map(|_| true)
        .map_err(|_| ReadError::Text)
}

#[inline(always)]
pub(crate) fn key_tag(key: &[u8]) -> u64 {
    (key.len() as u64 & 0xFF) | (u64::from(key.last().copied().unwrap_or_default()) << 8)
}

#[cold]
#[inline(never)]
fn repeats(payload: &[u8], slots: &[Slot]) -> bool {
    let keys = || {
        let (mut rest, mut slots) = (payload, bare(slots));
        core::iter::from_fn(move || {
            let (key, size, own) = step(rest, slots)?;
            rest = rest.get(size..)?;
            slots = slots.get(own..)?;
            Some(key)
        })
    };
    let mut few = [&[][..]; 16];
    for (count, key) in keys().enumerate() {
        let Some(place) = few.get_mut(count) else {
            let mut all: Vec<&[u8]> = keys().collect();
            all.sort_unstable();
            return all.windows(2).any(|pair| pair.first() == pair.last());
        };
        *place = key;
        if few.iter().take(count).any(|held| *held == key) {
            return true;
        }
    }
    false
}
