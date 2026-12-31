use std::borrow::Cow;

use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, Budget, DOUBLE_ID, END_ID, EncodedTag, FLOAT_ID, INT_ARRAY_ID, INT_ID,
    Kind, LONG_ARRAY_ID, LONG_ID, MAX_DEPTH, ReadError, SHORT_ID, STRING_ID, StrRef,
};
use serde::de;

use crate::walk_error::{Refusal, WalkError};

#[derive(Clone, Copy)]
pub(crate) struct Reader<'de> {
    pub(crate) input: &'de [u8],
    pub(crate) bytes: u64,
    pub(crate) tags: u64,
    limit: Budget,
    level: u32,
    pub(crate) pending: u8,
    pub(crate) exact: bool,
    dirty: bool,
    broken: Option<ReadError>,
}

#[derive(Clone, Copy)]
pub(crate) struct Mark<'de> {
    input: &'de [u8],
    bytes: u64,
    tags: u64,
    level: u32,
}

#[derive(Clone, Copy)]
pub(crate) enum Num {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

#[inline(always)]
pub(crate) const fn width(id: u8) -> usize {
    match id {
        BYTE_ID => 1,
        SHORT_ID => 2,
        INT_ID | FLOAT_ID => 4,
        LONG_ID | DOUBLE_ID => 8,
        _ => 0,
    }
}

#[inline(always)]
pub(crate) fn split_number(input: &mut &[u8], id: u8) -> Option<Num> {
    #[inline(always)]
    fn head<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
        let (&head, rest) = input.split_first_chunk()?;
        *input = rest;
        Some(head)
    }
    Some(match id {
        BYTE_ID => Num::Byte(i8::from_be_bytes(head(input)?)),
        SHORT_ID => Num::Short(i16::from_be_bytes(head(input)?)),
        INT_ID => Num::Int(i32::from_be_bytes(head(input)?)),
        LONG_ID => Num::Long(i64::from_be_bytes(head(input)?)),
        FLOAT_ID => Num::Float(f32::from_be_bytes(head(input)?)),
        DOUBLE_ID => Num::Double(f64::from_be_bytes(head(input)?)),
        _ => return None,
    })
}

impl<'de> Reader<'de> {
    #[inline]
    pub(crate) fn new(input: &'de [u8], limit: Budget, exact: bool) -> Self {
        Self {
            input,
            bytes: 0,
            tags: 1,
            limit,
            level: 0,
            pending: END_ID,
            exact,
            dirty: false,
            broken: None,
        }
    }

    #[inline]
    pub(crate) fn dirty(&self) -> bool {
        self.dirty
    }

    #[inline]
    pub(crate) fn broken(&self) -> Option<ReadError> {
        self.broken
    }

    #[inline]
    pub(crate) fn finish<T>(
        &mut self,
        value: Result<T, WalkError>,
        input: &mut &'de [u8],
        budget: &mut Budget,
    ) -> Result<T, WalkError> {
        if let Some(error) = self.broken {
            return Err(WalkError::Refused(Refusal::Read(error)));
        }
        let value = value?;
        let (Some(bytes), Some(tags)) = (
            budget.bytes.checked_sub(self.bytes),
            budget.tags.checked_sub(self.tags),
        ) else {
            return Err(self.fail(ReadError::Budget));
        };
        *budget = Budget { bytes, tags };
        *input = self.input;
        Ok(value)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn fail(&mut self, error: ReadError) -> WalkError {
        let error = *self.broken.get_or_insert(error);
        self.input = &[];
        self.pending = END_ID;
        WalkError::Refused(Refusal::Read(error))
    }

    #[inline]
    pub(crate) fn within_budget(&mut self) -> Result<(), WalkError> {
        if self.bytes > self.limit.bytes || self.tags > self.limit.tags {
            return Err(self.fail(ReadError::Budget));
        }
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn take<const N: usize>(&mut self) -> Result<[u8; N], WalkError> {
        match self.input.split_first_chunk() {
            Some((&head, rest)) => {
                self.input = rest;
                Ok(head)
            }
            None => Err(self.fail(ReadError::UnexpectedEnd)),
        }
    }

    #[inline(always)]
    pub(crate) fn slice(&mut self, length: usize) -> Result<&'de [u8], WalkError> {
        match self.input.split_at_checked(length) {
            Some((head, rest)) => {
                self.input = rest;
                Ok(head)
            }
            None => Err(self.fail(ReadError::UnexpectedEnd)),
        }
    }

    #[inline(always)]
    pub(crate) fn string(&mut self) -> Result<&'de [u8], WalkError> {
        let length = u16::from_be_bytes(self.take()?);
        self.slice(usize::from(length))
    }

    #[inline(always)]
    pub(crate) fn count(&mut self) -> Result<usize, WalkError> {
        let length = i32::from_be_bytes(self.take()?);
        match usize::try_from(length) {
            Ok(count) => Ok(count),
            Err(_) => Err(self.fail(ReadError::NegativeLength(length))),
        }
    }

    #[inline(always)]
    pub(crate) fn text(&mut self) -> Result<&'de [u8], WalkError> {
        let text = self.string()?;
        self.bytes += 2 * text.len() as u64;
        Ok(text)
    }

    #[inline(always)]
    pub(crate) fn array(&mut self, width: usize) -> Result<&'de [u8], WalkError> {
        let count = self.count()?;
        let Some(length) = count.checked_mul(width) else {
            return Err(self.fail(ReadError::UnexpectedEnd));
        };
        let payload = self.slice(length)?;
        self.bytes += length as u64;
        Ok(payload)
    }

    #[inline(always)]
    pub(crate) fn number(&mut self, id: u8) -> Result<Num, WalkError> {
        match split_number(&mut self.input, id) {
            Some(number) => Ok(number),
            None => Err(self.fail(ReadError::UnexpectedEnd)),
        }
    }

    #[inline]
    pub(crate) fn enter(&mut self) -> Result<(), WalkError> {
        if self.level >= MAX_DEPTH {
            return Err(self.fail(ReadError::TooDeep));
        }
        self.level += 1;
        Ok(())
    }

    #[inline]
    pub(crate) fn leave(&mut self) {
        self.level = self.level.saturating_sub(1);
    }

    #[inline]
    pub(crate) fn mark(&self) -> Mark<'de> {
        Mark {
            input: self.input,
            bytes: self.bytes,
            tags: self.tags,
            level: self.level,
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn recover(&mut self, mark: Mark<'de>, id: u8) {
        if self.broken.is_some() {
            return;
        }
        self.input = mark.input;
        self.bytes = mark.bytes;
        self.tags = mark.tags;
        self.level = mark.level;
        self.pending = END_ID;
        self.dirty = true;
        if self.skip(id).is_err() {
            debug_assert!(self.broken.is_some(), "a failed skip records its error");
        }
    }

    #[inline]
    pub(crate) fn skip(&mut self, id: u8) -> Result<(), WalkError> {
        match id {
            BYTE_ID..=DOUBLE_ID => {
                let size = width(id);
                self.slice(size)?;
                self.bytes += size as u64;
                Ok(())
            }
            BYTE_ARRAY_ID => self.array(1).map(drop),
            INT_ARRAY_ID => self.array(4).map(drop),
            LONG_ARRAY_ID => self.array(8).map(drop),
            STRING_ID => self.text().map(drop),
            _ => self.skip_nested(id),
        }
    }

    #[inline(never)]
    fn skip_nested(&mut self, id: u8) -> Result<(), WalkError> {
        let Some(kind) = Kind::from_id(id) else {
            return Err(self.fail(ReadError::UnknownKind(id)));
        };
        let allowed = Budget {
            bytes: self.limit.bytes.saturating_sub(self.bytes),
            tags: self.limit.tags.saturating_sub(self.tags).saturating_add(1),
        };
        let mut left = allowed;
        match EncodedTag::read_payload(&mut self.input, kind, self.level, &mut left) {
            Ok(_) => {
                self.bytes += allowed.bytes.saturating_sub(left.bytes);
                self.tags += allowed.tags.saturating_sub(left.tags).saturating_sub(1);
                Ok(())
            }
            Err(error) => Err(self.fail(error)),
        }
    }

    #[inline]
    pub(crate) fn skip_pending(&mut self) -> Result<(), WalkError> {
        match std::mem::replace(&mut self.pending, END_ID) {
            END_ID => Ok(()),
            id => self.skip(id),
        }
    }
}

#[inline]
pub(crate) fn visit_text<'de, V: de::Visitor<'de>>(
    text: &'de [u8],
    visitor: V,
) -> Result<V::Value, WalkError> {
    match StrRef::new(text).to_str() {
        Ok(Cow::Borrowed(text)) => visitor.visit_borrowed_str(text),
        Ok(Cow::Owned(text)) => visitor.visit_string(text),
        Err(_) => Err(WalkError::Refused(Refusal::MalformedString)),
    }
}
