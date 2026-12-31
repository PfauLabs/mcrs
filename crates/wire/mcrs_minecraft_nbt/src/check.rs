use alloc::vec::Vec;

use crate::budget::Budget;
use crate::error::{MAX_DEPTH, ReadError};
use crate::kind::{
    BYTE_ARRAY_ID, BYTE_ID, COMPOUND_ID, DOUBLE_ID, END_ID, FLOAT_ID, INT_ARRAY_ID, INT_ID, Kind,
    LIST_ID, LONG_ARRAY_ID, LONG_ID, SHORT_ID, STRING_ID,
};
use crate::payload::{fixed_size, take_array, take_string};

const INDEX_KEPT_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    length: u32,
    inner: u32,
}

impl Slot {
    #[inline]
    pub(crate) fn length(self) -> usize {
        self.length as usize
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
    Level(u32),
    Floats {
        kind: Kind,
        left: usize,
        count: usize,
    },
}

const IN_COMPOUND: u64 = u64::MAX;
const LIST_OF_LISTS: u64 = 1;
const ONE_ELEMENT: u64 = 2;

struct Pass<'a, 's, V, const INDEXED: bool> {
    rest: &'a [u8],
    total: usize,
    charge_beyond_input: i64,
    tags: u64,
    tag_limit: u64,
    slots: &'s mut Vec<Slot>,
    slot: usize,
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
    let mut pass = Pass::<_, INDEXED> {
        rest: input,
        total: input.len(),
        charge_beyond_input: 0,
        tags: 1,
        tag_limit: budget.tags,
        slots,
        slot: 0,
        visit,
    };
    pass.root(kind.id(), level)?;
    let consumed = input.len() - pass.rest.len();
    if matches!(kind, Kind::List | Kind::Compound) {
        container_length(consumed)?;
    }
    let charge = (consumed as u64).wrapping_add_signed(pass.charge_beyond_input);
    let (Some(bytes), Some(tags)) = (
        budget.bytes.checked_sub(charge),
        budget.tags.checked_sub(pass.tags),
    ) else {
        return Err(ReadError::Budget);
    };
    *budget = Budget { bytes, tags };
    Ok(pass.rest)
}

#[inline(always)]
fn container_length(length: usize) -> Result<(), ReadError> {
    match i32::try_from(length) {
        Ok(_) => Ok(()),
        Err(_) => Err(ReadError::TooLarge),
    }
}

impl<'a, V: FnMut(Found<'a>), const INDEXED: bool> Pass<'a, '_, V, INDEXED> {
    #[inline(always)]
    fn root(&mut self, mut id: u8, level: u32) -> Result<(), ReadError> {
        let mut parents = [0_u32; MAX_DEPTH as usize];
        let mut depth = 0_usize;
        let mut open = IN_COMPOUND;
        loop {
            let entered = match id {
                BYTE_ID => {
                    self.scalar(1)?;
                    None
                }
                SHORT_ID => {
                    self.scalar(2)?;
                    None
                }
                INT_ID => {
                    self.scalar(4)?;
                    None
                }
                LONG_ID => {
                    self.scalar(8)?;
                    None
                }
                STRING_ID => {
                    self.text()?;
                    None
                }
                COMPOUND_ID => {
                    self.enter(level, depth)?;
                    self.open_slot(self.position())?;
                    Some(IN_COMPOUND)
                }
                LIST_ID => {
                    self.enter(level, depth)?;
                    self.list()?
                }
                _ => {
                    self.leaf(id)?;
                    None
                }
            };
            if let Some(entered) = entered {
                if let Some(parent) = depth.checked_sub(1) {
                    *parents.get_mut(parent).ok_or(ReadError::TooDeep)? = open as u32;
                }
                depth += 1;
                open = entered;
            }
            loop {
                if depth == 0 {
                    return Ok(());
                }
                if open == IN_COMPOUND {
                    id = self.byte()?;
                    if id != END_ID {
                        self.key(id)?;
                        break;
                    }
                } else if open >= ONE_ELEMENT {
                    open -= ONE_ELEMENT;
                    id = if open & LIST_OF_LISTS == 0 {
                        COMPOUND_ID
                    } else {
                        LIST_ID
                    };
                    break;
                }
                self.close_slot();
                depth -= 1;
                if let Some(parent) = depth.checked_sub(1) {
                    let saved = *parents.get(parent).ok_or(ReadError::TooDeep)?;
                    open = if saved == u32::MAX {
                        IN_COMPOUND
                    } else {
                        saved.into()
                    };
                }
            }
        }
    }

    #[inline(always)]
    fn key(&mut self, id: u8) -> Result<(), ReadError> {
        let Some(key) = take_string(&mut self.rest) else {
            return Err(without_key(id));
        };
        self.string_charge(key);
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
        (self.visit)(Found::Level(around as u32 + 1));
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
        (self.visit)(Found::Value(text));
        Ok(())
    }

    #[inline(always)]
    fn string_charge(&mut self, text: &[u8]) {
        self.charge_beyond_input += text.len() as i64 - 2;
    }

    #[inline(always)]
    fn floats(&mut self, kind: Kind, count: usize) {
        (self.visit)(Found::Floats {
            kind,
            left: self.rest.len(),
            count,
        });
    }

    #[inline(always)]
    fn leaf(&mut self, id: u8) -> Result<(), ReadError> {
        match id {
            BYTE_ID => self.scalar(1),
            SHORT_ID => self.scalar(2),
            INT_ID => self.scalar(4),
            LONG_ID => self.scalar(8),
            FLOAT_ID => {
                self.floats(Kind::Float, 1);
                self.scalar(4)
            }
            DOUBLE_ID => {
                self.floats(Kind::Double, 1);
                self.scalar(8)
            }
            BYTE_ARRAY_ID => self.array(1),
            INT_ARRAY_ID => self.array(4),
            LONG_ARRAY_ID => self.array(8),
            STRING_ID => self.text(),
            _ => Err(ReadError::UnknownKind(id)),
        }
    }

    #[inline(always)]
    fn list(&mut self) -> Result<Option<u64>, ReadError> {
        let start = self.position();
        let id = self.byte()?;
        let count = self.length()?;
        if count == 0 {
            return Ok(None);
        }
        if id == END_ID {
            return Err(ReadError::EndList(i32::try_from(count).unwrap_or(i32::MAX)));
        }
        let kind = Kind::from_id(id).ok_or(ReadError::UnknownKind(id))?;
        if let Some(size) = fixed_size(kind) {
            let total = count.checked_mul(size).ok_or(ReadError::UnexpectedEnd)?;
            if matches!(kind, Kind::Float | Kind::Double) {
                self.floats(kind, count);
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
            _ => {
                self.open_slot(start)?;
                for _ in 0..count {
                    self.leaf(id)?;
                }
                self.close_slot();
                return Ok(None);
            }
        };
        self.open_slot(start)?;
        Ok(Some(count as u64 * ONE_ELEMENT + u64::from(of_lists)))
    }

    #[inline(always)]
    fn open_slot(&mut self, start: usize) -> Result<(), ReadError> {
        if INDEXED {
            if self.tags > self.tag_limit {
                return Err(ReadError::Budget);
            }
            let parent = self.slot as u32;
            self.slot = self.slots.len();
            self.slots.push(Slot {
                length: start as u32,
                inner: parent,
            });
        }
        Ok(())
    }

    #[inline(always)]
    fn close_slot(&mut self) {
        if !INDEXED {
            return;
        }
        let inner = (self.slots.len() - self.slot - 1) as u32;
        let end = self.position() as u32;
        if let Some(entry) = self.slots.get_mut(self.slot) {
            self.slot = entry.inner as usize;
            *entry = Slot {
                length: end.wrapping_sub(entry.length),
                inner,
            };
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
