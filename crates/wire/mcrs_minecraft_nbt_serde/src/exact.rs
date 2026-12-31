use std::borrow::Cow;
use std::fmt;

use mcrs_minecraft_nbt::{
    BYTE_ARRAY_ID, BYTE_ID, Budget, COMPOUND_ID, DOUBLE_ID, END_ID, EncodedTag, FLOAT_ID,
    INT_ARRAY_ID, INT_ID, Kind, LIST_ID, LONG_ARRAY_ID, LONG_ID, MAX_DEPTH, NBT_ARRAY_TAG,
    NBT_BYTE_ARRAY_TAG, NBT_INT_ARRAY_TAG, NBT_LONG_ARRAY_TAG, Number, ReadError, SHORT_ID,
    STRING_ID, StrRef,
};
use serde::de::value::BorrowedBytesDeserializer;
use serde::de::{self, Deserialize, DeserializeSeed, SeqAccess, Visitor};
use serde::forward_to_deserialize_any;

use crate::error::Error;
use crate::nbt_array::NBT_LIST_TAG;
use crate::number::{NumberDeserializer, size, split_number};

#[cold]
#[inline(never)]
pub(crate) fn item<'de, T: Deserialize<'de>>(
    id: u8,
    input: &'de [u8],
) -> Result<(T, &'de [u8]), Error> {
    let mut reader = Reader::new(input, Budget::unlimited());
    let mut items = Items {
        reader: &mut reader,
        id,
        left: 1,
        hint: 1,
    };
    let value = items.next_element()?.ok_or_else(Error::mismatch)?;
    match reader.broken {
        Some(error) => Err(Error::read(error)),
        None => Ok((value, reader.input)),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Reader<'de> {
    input: &'de [u8],
    bytes: u64,
    tags: u64,
    limit: Budget,
    level: u32,
    pending: u8,
    allowance: usize,
    broken: Option<ReadError>,
}

#[derive(Clone, Copy)]
struct Mark<'de> {
    input: &'de [u8],
    bytes: u64,
    tags: u64,
    level: u32,
}

impl<'de> Reader<'de> {
    #[inline]
    pub(crate) fn new(input: &'de [u8], limit: Budget) -> Self {
        Self {
            input,
            bytes: 0,
            tags: 1,
            limit,
            level: 0,
            pending: END_ID,
            allowance: input.len(),
            broken: None,
        }
    }

    #[inline]
    pub(crate) fn root<S: DeserializeSeed<'de>>(
        &mut self,
        id: u8,
        seed: S,
    ) -> Result<S::Value, Error> {
        element(self, id, seed)
    }

    #[inline]
    pub(crate) fn finish(&self, input: &mut &'de [u8], budget: &mut Budget) -> Result<(), Error> {
        if let Some(error) = self.broken {
            return Err(Error::read(error));
        }
        let (Some(bytes), Some(tags)) = (
            budget.bytes.checked_sub(self.bytes),
            budget.tags.checked_sub(self.tags),
        ) else {
            return Err(Error::read(ReadError::Budget));
        };
        if self.limit != Budget::unlimited() {
            *budget = Budget { bytes, tags };
        }
        *input = self.input;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn fail(&mut self, error: ReadError) -> Error {
        let error = *self.broken.get_or_insert(error);
        self.input = &[];
        self.pending = END_ID;
        Error::read(error)
    }

    #[inline]
    fn within_budget(&mut self) -> Result<(), Error> {
        if self.bytes > self.limit.bytes || self.tags > self.limit.tags {
            return Err(self.fail(ReadError::Budget));
        }
        Ok(())
    }

    #[inline(always)]
    pub(crate) fn take<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        match self.input.split_first_chunk() {
            Some((&head, rest)) => {
                self.input = rest;
                Ok(head)
            }
            None => Err(self.fail(ReadError::UnexpectedEnd)),
        }
    }

    #[inline(always)]
    fn slice(&mut self, length: usize) -> Result<&'de [u8], Error> {
        match self.input.split_at_checked(length) {
            Some((head, rest)) => {
                self.input = rest;
                Ok(head)
            }
            None => Err(self.fail(ReadError::UnexpectedEnd)),
        }
    }

    #[inline(always)]
    pub(crate) fn string(&mut self) -> Result<StrRef<'de>, Error> {
        match StrRef::read(&mut self.input) {
            Ok(text) => Ok(text),
            Err(error) => Err(self.fail(error)),
        }
    }

    #[inline(always)]
    fn count(&mut self) -> Result<usize, Error> {
        let length = i32::from_be_bytes(self.take()?);
        match usize::try_from(length) {
            Ok(count) => Ok(count),
            Err(_) => Err(self.fail(ReadError::NegativeLength(length))),
        }
    }

    #[inline(always)]
    fn text(&mut self) -> Result<StrRef<'de>, Error> {
        let text = self.string()?;
        self.bytes += 2 * text.as_bytes().len() as u64;
        self.within_budget()?;
        Ok(text)
    }

    #[inline(always)]
    fn entry(&mut self) -> Result<Option<(u8, StrRef<'de>)>, Error> {
        let [id] = self.take()?;
        self.bytes += 1;
        if id == END_ID {
            return Ok(None);
        }
        self.tags += 1;
        Ok(Some((id, self.text()?)))
    }

    fn last_entry(&mut self, entries: usize) -> Result<(u8, StrRef<'de>), Error> {
        for _ in 1..entries {
            if let Some((id, _)) = self.entry()? {
                self.skip(id)?;
            }
        }
        self.entry()?.ok_or_else(Error::mismatch)
    }

    #[inline(always)]
    fn array(&mut self, width: usize) -> Result<&'de [u8], Error> {
        let count = self.count()?;
        let Some(length) = count.checked_mul(width) else {
            return Err(self.fail(ReadError::UnexpectedEnd));
        };
        let payload = self.slice(length)?;
        self.bytes += length as u64;
        self.within_budget()?;
        Ok(payload)
    }

    #[inline(always)]
    fn number(&mut self, id: u8) -> Result<Number, Error> {
        match split_number(&mut self.input, id) {
            Some(number) => Ok(number),
            None => Err(self.fail(ReadError::UnexpectedEnd)),
        }
    }

    #[inline]
    fn allow(&mut self, count: usize) -> usize {
        let allowed = count.min(self.allowance);
        self.allowance -= allowed;
        allowed
    }

    #[inline]
    fn enter(&mut self) -> Result<(), Error> {
        if self.level >= MAX_DEPTH {
            return Err(self.fail(ReadError::TooDeep));
        }
        self.level += 1;
        Ok(())
    }

    #[inline]
    fn leave(&mut self) {
        self.level = self.level.saturating_sub(1);
    }

    #[inline]
    fn mark(&self) -> Mark<'de> {
        Mark {
            input: self.input,
            bytes: self.bytes,
            tags: self.tags,
            level: self.level,
        }
    }

    #[cold]
    #[inline(never)]
    fn recover(&mut self, mark: Mark<'de>, id: u8) {
        if self.broken.is_some() {
            return;
        }
        self.input = mark.input;
        self.bytes = mark.bytes;
        self.tags = mark.tags;
        self.level = mark.level;
        self.pending = END_ID;
        if self.skip(id).is_err() {
            debug_assert!(self.broken.is_some(), "a failed skip records its error");
        }
    }

    #[inline]
    fn skip(&mut self, id: u8) -> Result<(), Error> {
        match id {
            BYTE_ID..=DOUBLE_ID => {
                let size = size(id);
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
    fn skip_nested(&mut self, id: u8) -> Result<(), Error> {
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
    fn skip_pending(&mut self) -> Result<(), Error> {
        match std::mem::replace(&mut self.pending, END_ID) {
            END_ID => Ok(()),
            id => self.skip(id),
        }
    }
}

#[inline]
fn visit_text<'de, V: de::Visitor<'de>>(text: StrRef<'de>, visitor: V) -> Result<V::Value, Error> {
    match text.to_str() {
        Ok(Cow::Borrowed(text)) => visitor.visit_borrowed_str(text),
        Ok(Cow::Owned(text)) => visitor.visit_string(text),
        Err(_) => Err(Error::malformed_string()),
    }
}
struct Value<'r, 'de> {
    reader: &'r mut Reader<'de>,
    id: u8,
}

impl<'r, 'de> Value<'r, 'de> {
    #[inline(always)]
    fn claim(self) -> (&'r mut Reader<'de>, u8) {
        self.reader.pending = END_ID;
        (self.reader, self.id)
    }

    #[inline(always)]
    fn scalar(self) -> Result<NumberDeserializer<Error>, Self> {
        if !matches!(self.id, BYTE_ID..=DOUBLE_ID) {
            return Err(self);
        }
        let (reader, id) = self.claim();
        reader.bytes += size(id) as u64;
        match reader.number(id) {
            Ok(number) => Ok(NumberDeserializer::new(number)),
            Err(_) => Err(Value { reader, id: END_ID }),
        }
    }

    #[inline]
    fn seq<V: Visitor<'de>>(
        reader: &'r mut Reader<'de>,
        id: u8,
        visitor: V,
    ) -> Result<V::Value, Error> {
        match id {
            BYTE_ARRAY_ID => {
                let payload = reader.array(1)?;
                visitor.visit_seq(Scalars::<BYTE_ID>::new(payload))
            }
            INT_ARRAY_ID => {
                let payload = reader.array(4)?;
                visitor.visit_seq(Scalars::<INT_ID>::new(payload))
            }
            LONG_ARRAY_ID => {
                let payload = reader.array(8)?;
                visitor.visit_seq(Scalars::<LONG_ID>::new(payload))
            }
            _ => Self::list(reader, visitor),
        }
    }

    fn list<V: Visitor<'de>>(reader: &mut Reader<'de>, visitor: V) -> Result<V::Value, Error> {
        let mark = reader.mark();
        let value = Self::elements(&mut *reader, visitor);
        if value.is_err() {
            reader.recover(mark, LIST_ID);
        }
        value
    }

    #[inline]
    fn elements<V: Visitor<'de>>(reader: &mut Reader<'de>, visitor: V) -> Result<V::Value, Error> {
        reader.enter()?;
        let [element] = reader.take()?;
        let count = reader.count()?;
        reader.bytes += 5 + 4 * count as u64;
        if count != 0 && element == END_ID {
            let count = i32::try_from(count).unwrap_or(i32::MAX);
            return Err(reader.fail(ReadError::EndList(count)));
        }
        if count != 0 && !(BYTE_ID..=LONG_ARRAY_ID).contains(&element) {
            return Err(reader.fail(ReadError::UnknownKind(element)));
        }
        reader.tags += count as u64;
        reader.within_budget()?;
        if count != 0 && (BYTE_ID..=DOUBLE_ID).contains(&element) {
            let Some(length) = count.checked_mul(size(element)) else {
                return Err(reader.fail(ReadError::UnexpectedEnd));
            };
            let payload = reader.slice(length)?;
            reader.bytes += length as u64;
            reader.within_budget()?;
            reader.leave();
            return match element {
                BYTE_ID => visitor.visit_seq(Scalars::<BYTE_ID>::new(payload)),
                SHORT_ID => visitor.visit_seq(Scalars::<SHORT_ID>::new(payload)),
                INT_ID => visitor.visit_seq(Scalars::<INT_ID>::new(payload)),
                LONG_ID => visitor.visit_seq(Scalars::<LONG_ID>::new(payload)),
                FLOAT_ID => visitor.visit_seq(Scalars::<FLOAT_ID>::new(payload)),
                _ => visitor.visit_seq(Scalars::<DOUBLE_ID>::new(payload)),
            };
        }
        if count > reader.input.len() {
            return Err(reader.fail(ReadError::UnexpectedEnd));
        }
        let hint = reader.allow(count);
        let mut items = Items {
            reader: &mut *reader,
            id: element,
            left: count,
            hint,
        };
        let value = visitor.visit_seq(&mut items)?;
        items.drain()?;
        reader.leave();
        Ok(value)
    }

    fn compound<V: Visitor<'de>>(
        reader: &mut Reader<'de>,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let mark = reader.mark();
        let value = Self::entries(&mut *reader, fields, visitor);
        if value.is_err() {
            reader.recover(mark, COMPOUND_ID);
        }
        value
    }

    #[inline]
    fn entries<V: Visitor<'de>>(
        reader: &mut Reader<'de>,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        reader.enter()?;
        let mut entries = Entries::new(reader, fields);
        let value = visitor.visit_map(&mut entries)?;
        entries.drain()?;
        reader.within_budget()?;
        reader.leave();
        Ok(value)
    }
}

macro_rules! scalar_or_any {
    ($($method:ident)*) => {$(
        #[inline]
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.scalar() {
                Ok(scalar) => scalar.$method(visitor),
                Err(value) => value.deserialize_any(visitor),
            }
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Value<'_, 'de> {
    type Error = Error;

    scalar_or_any!(
        deserialize_bool
        deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64
        deserialize_f32 deserialize_f64
    );

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if matches!(self.id, BYTE_ID..=DOUBLE_ID) {
            return match self.scalar() {
                Ok(scalar) => scalar.deserialize_any(visitor),
                Err(value) => Err(value.reader.fail(ReadError::UnexpectedEnd)),
            };
        }
        let (reader, id) = self.claim();
        match id {
            STRING_ID => {
                let text = reader.text()?;
                visit_text(text, visitor)
            }
            COMPOUND_ID => Self::compound(reader, &[], visitor),
            BYTE_ARRAY_ID | LIST_ID | INT_ARRAY_ID | LONG_ARRAY_ID => {
                Self::seq(reader, id, visitor)
            }
            _ => Err(reader.fail(ReadError::UnknownKind(id))),
        }
    }

    #[inline]
    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.id != STRING_ID {
            return self.deserialize_any(visitor);
        }
        let (reader, _) = self.claim();
        let text = reader.text()?;
        visit_text(text, visitor)
    }

    #[inline]
    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    #[inline]
    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let element = match self.id {
            BYTE_ARRAY_ID => 1,
            INT_ARRAY_ID => 4,
            LONG_ARRAY_ID => 8,
            _ => return self.deserialize_any(visitor),
        };
        let (reader, _) = self.claim();
        let payload = reader.array(element)?;
        visitor.visit_borrowed_bytes(payload)
    }

    #[inline]
    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_bytes(visitor)
    }

    #[inline]
    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.id {
            BYTE_ARRAY_ID | LIST_ID | INT_ARRAY_ID | LONG_ARRAY_ID => {
                let (reader, id) = self.claim();
                Self::seq(reader, id, visitor)
            }
            _ => self.deserialize_any(visitor),
        }
    }

    #[inline]
    fn deserialize_tuple<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    #[inline]
    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    #[inline]
    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.id != COMPOUND_ID {
            return self.deserialize_any(visitor);
        }
        let (reader, _) = self.claim();
        Self::compound(reader, &[], visitor)
    }

    #[inline]
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if self.id != COMPOUND_ID {
            return self.deserialize_any(visitor);
        }
        let (reader, _) = self.claim();
        Self::compound(reader, fields, visitor)
    }

    #[inline]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_ignored_any(visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_ignored_any(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let (reader, id) = self.claim();
        reader.skip(id)?;
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        if name == NBT_LIST_TAG {
            let list = (self.id == LIST_ID).then_some(self.reader.input);
            return self.deserialize_seq(Lending { visitor, list });
        }
        if name != NBT_ARRAY_TAG {
            return visitor.visit_newtype_struct(self);
        }
        let (variant, element) = match self.id {
            BYTE_ARRAY_ID => (NBT_BYTE_ARRAY_TAG, BYTE_ID),
            INT_ARRAY_ID => (NBT_INT_ARRAY_TAG, INT_ID),
            LONG_ARRAY_ID => (NBT_LONG_ARRAY_TAG, LONG_ID),
            _ => return visitor.visit_newtype_struct(self),
        };
        let (reader, _) = self.claim();
        let bytes = reader.array(size(element))?;
        let payload = Payload { bytes, element };
        visitor.visit_enum(Variant::Array { variant, payload })
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.id {
            STRING_ID => {
                let (reader, _) = self.claim();
                let text = reader.text()?;
                visitor.visit_enum(Variant::Unit(text))
            }
            COMPOUND_ID => {
                let (reader, _) = self.claim();
                let mark = reader.mark();
                let value = Variant::read(&mut *reader, visitor);
                if value.is_err() {
                    reader.recover(mark, COMPOUND_ID);
                }
                value
            }
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_i128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::mismatch())
    }

    fn deserialize_u128<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::mismatch())
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

struct Key<'de>(StrRef<'de>);

impl<'de> de::Deserializer<'de> for Key<'de> {
    type Error = Error;

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visit_text(self.0, visitor)
    }

    #[inline]
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    #[inline]
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_enum(Variant::Unit(self.0))
    }

    fn deserialize_char<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::mismatch())
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}

struct Payload<'de> {
    bytes: &'de [u8],
    element: u8,
}

impl<'de> de::Deserializer<'de> for Payload<'de> {
    type Error = Error;

    #[inline]
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_borrowed_bytes(self.bytes)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.element {
            BYTE_ID => visitor.visit_seq(Scalars::<BYTE_ID>::new(self.bytes)),
            INT_ID => visitor.visit_seq(Scalars::<INT_ID>::new(self.bytes)),
            _ => visitor.visit_seq(Scalars::<LONG_ID>::new(self.bytes)),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct tuple tuple_struct map struct enum identifier
        ignored_any
    }

    fn is_human_readable(&self) -> bool {
        false
    }
}

fn element<'de, S: DeserializeSeed<'de>>(
    reader: &mut Reader<'de>,
    id: u8,
    seed: S,
) -> Result<S::Value, Error> {
    reader.pending = id;
    let value = seed.deserialize(Value {
        reader: &mut *reader,
        id,
    })?;
    reader.skip_pending()?;
    Ok(value)
}
struct Entries<'r, 'de> {
    reader: &'r mut Reader<'de>,
    value: u8,
    ended: bool,
    fields: &'static [&'static str],
    last: Vec<usize>,
}

impl<'r, 'de> Entries<'r, 'de> {
    #[inline]
    fn new(reader: &'r mut Reader<'de>, fields: &'static [&'static str]) -> Self {
        let last = if fields.is_empty() {
            Vec::new()
        } else {
            last_places(*reader, fields)
        };
        Self {
            reader,
            value: END_ID,
            ended: false,
            fields,
            last,
        }
    }

    #[inline(always)]
    fn key(&mut self) -> Result<Option<StrRef<'de>>, Error> {
        loop {
            if self.ended {
                return Ok(None);
            }
            let at = self.reader.input.len();
            let Some((id, key)) = self.reader.entry()? else {
                self.ended = true;
                return Ok(None);
            };
            if !self.last.is_empty() && self.replaced(key, at) {
                self.reader.skip(id)?;
                continue;
            }
            self.value = id;
            return Ok(Some(key));
        }
    }

    #[cold]
    fn replaced(&self, key: StrRef<'_>, at: usize) -> bool {
        place_of(self.fields, key)
            .and_then(|field| self.last.get(field))
            .is_some_and(|&last| last != at)
    }

    #[inline]
    fn drain(&mut self) -> Result<(), Error> {
        loop {
            if self.value != END_ID {
                let id = std::mem::replace(&mut self.value, END_ID);
                self.reader.skip(id)?;
            }
            if self.key()?.is_none() {
                return Ok(());
            }
        }
    }
}

fn place_of(fields: &[&str], key: StrRef<'_>) -> Option<usize> {
    fields.iter().position(|&field| key == *field)
}

#[cold]
#[inline(never)]
fn last_places(mut probe: Reader<'_>, fields: &[&str]) -> Vec<usize> {
    let mut last = vec![0; fields.len()];
    loop {
        let at = probe.input.len();
        let Ok([id]) = probe.take() else { break };
        if id == END_ID {
            break;
        }
        let Ok(key) = probe.text() else { break };
        if let Some(place) = place_of(fields, key).and_then(|field| last.get_mut(field)) {
            *place = at;
        }
        if probe.skip(id).is_err() {
            break;
        }
    }
    last
}

impl<'de> de::MapAccess<'de> for Entries<'_, 'de> {
    type Error = Error;

    #[inline]
    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        if self.value != END_ID {
            let id = std::mem::replace(&mut self.value, END_ID);
            self.reader.skip(id)?;
        }
        match self.key()? {
            Some(key) => seed.deserialize(Key(key)).map(Some),
            None => Ok(None),
        }
    }

    #[inline]
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let id = std::mem::replace(&mut self.value, END_ID);
        if id == END_ID {
            return Err(Error::mismatch());
        }
        element(self.reader, id, seed)
    }
}

struct Items<'r, 'de> {
    reader: &'r mut Reader<'de>,
    id: u8,
    left: usize,
    hint: usize,
}

impl Items<'_, '_> {
    #[inline]
    fn drain(&mut self) -> Result<(), Error> {
        while self.left != 0 {
            self.left -= 1;
            self.reader.skip(self.id)?;
        }
        Ok(())
    }
}

impl<'de> de::SeqAccess<'de> for Items<'_, 'de> {
    type Error = Error;

    #[inline]
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        let Some(left) = self.left.checked_sub(1) else {
            return Ok(None);
        };
        self.left = left;
        if self.id == COMPOUND_ID
            && let [_, 0, 0, ..] = self.reader.input
            && let Some(wrapped) = wrapped_entries(*self.reader)
        {
            return unwrap(self.reader, wrapped, seed).map(Some);
        }
        element(self.reader, self.id, seed).map(Some)
    }

    #[inline]
    fn size_hint(&self) -> Option<usize> {
        Some(self.hint.min(self.left))
    }
}

#[cold]
#[inline(never)]
fn wrapped_entries(mut probe: Reader<'_>) -> Option<usize> {
    let mut entries = 0;
    loop {
        let [id] = probe.take().ok()?;
        if id == END_ID {
            return (entries != 0).then_some(entries);
        }
        if !probe.string().ok()?.as_bytes().is_empty() {
            return None;
        }
        probe.skip(id).ok()?;
        entries += 1;
    }
}

#[inline(never)]
fn unwrap<'de, T: DeserializeSeed<'de>>(
    reader: &mut Reader<'de>,
    entries: usize,
    seed: T,
) -> Result<T::Value, Error> {
    let mark = reader.mark();
    let value = (|| {
        reader.enter()?;
        let (id, _) = reader.last_entry(entries)?;
        let value = element(reader, id, seed)?;
        let [_] = reader.take()?;
        reader.bytes += 1;
        reader.leave();
        Ok(value)
    })();
    if value.is_err() {
        reader.recover(mark, COMPOUND_ID);
    }
    value
}

struct Scalars<'de, const ID: u8> {
    rest: &'de [u8],
}

impl<'de, const ID: u8> Scalars<'de, ID> {
    #[inline]
    fn new(rest: &'de [u8]) -> Self {
        Self { rest }
    }
}

impl<'de, const ID: u8> de::SeqAccess<'de> for Scalars<'de, ID> {
    type Error = Error;

    #[inline(always)]
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        match split_number(&mut self.rest, ID) {
            Some(number) => seed.deserialize(NumberDeserializer::new(number)).map(Some),
            None => Ok(None),
        }
    }

    #[inline]
    fn size_hint(&self) -> Option<usize> {
        Some(self.rest.len() / size(ID))
    }
}

enum Variant<'r, 'de> {
    Unit(StrRef<'de>),
    Array {
        variant: &'static str,
        payload: Payload<'de>,
    },
    Entry {
        reader: &'r mut Reader<'de>,
        key: StrRef<'de>,
        id: u8,
    },
}

impl<'r, 'de> Variant<'r, 'de> {
    fn read<V: Visitor<'de>>(reader: &'r mut Reader<'de>, visitor: V) -> Result<V::Value, Error> {
        reader.enter()?;
        let entries = same_key_entries(*reader);
        let (id, key) = reader.last_entry(entries)?;
        reader.pending = id;
        let value = visitor.visit_enum(Variant::Entry {
            reader: &mut *reader,
            key,
            id,
        })?;
        reader.skip_pending()?;
        let [end] = reader.take()?;
        reader.bytes += 1;
        if end != END_ID {
            return Err(Error::mismatch());
        }
        reader.leave();
        Ok(value)
    }
}

#[cold]
#[inline(never)]
fn same_key_entries(mut probe: Reader<'_>) -> usize {
    let mut first = None;
    let mut entries = 0;
    loop {
        let Ok([id]) = probe.take() else { return 1 };
        if id == END_ID {
            return entries.max(1);
        }
        let Ok(key) = probe.string() else { return 1 };
        if first.get_or_insert(key).as_bytes() != key.as_bytes() || probe.skip(id).is_err() {
            return 1;
        }
        entries += 1;
    }
}

impl<'de> de::EnumAccess<'de> for Variant<'_, 'de> {
    type Error = Error;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), Error> {
        let name = match &self {
            Self::Unit(text) => seed.deserialize(Key(*text))?,
            Self::Array { variant, .. } => {
                seed.deserialize(de::value::BorrowedStrDeserializer::new(variant))?
            }
            Self::Entry { key, .. } => seed.deserialize(Key(*key))?,
        };
        Ok((name, self))
    }
}

impl<'de> de::VariantAccess<'de> for Variant<'_, 'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        match self {
            Self::Unit(text) => visit_text(text, de::IgnoredAny).map(drop),
            _ => Err(Error::mismatch()),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        match self {
            Self::Array { payload, .. } => seed.deserialize(payload),
            Self::Entry { reader, id, .. } => seed.deserialize(Value { reader, id }),
            Self::Unit(..) => Err(Error::mismatch()),
        }
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        match self {
            Self::Entry { reader, id, .. } => {
                de::Deserializer::deserialize_seq(Value { reader, id }, visitor)
            }
            _ => Err(Error::mismatch()),
        }
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self {
            Self::Entry { reader, id, .. } => {
                de::Deserializer::deserialize_struct(Value { reader, id }, "", fields, visitor)
            }
            _ => Err(Error::mismatch()),
        }
    }
}
struct Lending<'de, V> {
    visitor: V,
    list: Option<&'de [u8]>,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Lending<'de, V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.visitor.expecting(f)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, items: A) -> Result<V::Value, A::Error> {
        self.visitor.visit_seq(Lent {
            items,
            ended: false,
            list: self.list,
        })
    }
}

struct Lent<'de, A> {
    items: A,
    ended: bool,
    list: Option<&'de [u8]>,
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Lent<'de, A> {
    type Error = A::Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, A::Error> {
        if self.ended {
            return self
                .list
                .take()
                .map(|list| seed.deserialize(BorrowedBytesDeserializer::new(list)))
                .transpose();
        }
        let item = self.items.next_element_seed(seed)?;
        self.ended = item.is_none();
        Ok(item)
    }
}
