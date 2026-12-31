use std::{mem, slice, vec};

use serde::de::{DeserializeSeed, Error as _, MapAccess, Visitor};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::chosen::Chosen;
use crate::data_value_ref::DataValueRef;
use crate::node::Format;
use crate::read_error::ReadError;
use crate::reader::{Key, Reader};
use crate::source::{Entry, Source};

pub(crate) const HELD: &str = "(held)";
const FLATTENED: &str = "(flattened) ";

pub(crate) fn has_flattened(declared: &[&str]) -> bool {
    declared.iter().any(|field| field.starts_with(FLATTENED))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nulls {
    Read,
    Dropped,
}

struct Entries<'a, I> {
    iter: I,
    nulls: Nulls,
    passed: usize,
    current: Option<Entry<'a>>,
}

impl<'a, I: Iterator<Item = Entry<'a>>> Entries<'a, I> {
    fn advance(&mut self) -> Option<Entry<'a>> {
        let Self {
            iter,
            nulls,
            passed,
            ..
        } = self;
        iter.inspect(|_| *passed = passed.saturating_add(1))
            .find(|(_, value)| *nulls == Nulls::Read || !value.is_null())
    }
}

impl<'de, 'a, I: Iterator<Item = Entry<'a>>> MapAccess<'de> for Entries<'a, I> {
    type Error = ReadError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, ReadError> {
        self.current = self.advance();
        (self.current.as_ref())
            .map(|(key, _)| seed.deserialize(Key(key)))
            .transpose()
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, ReadError> {
        let (key, value) = (self.current.take())
            .ok_or_else(|| ReadError::custom("a value is read after its key"))?;
        seed.deserialize(Reader(DataValueRef::of(value)))
            .map_err(|error| error.at_key(&key))
    }

    fn size_hint(&self) -> Option<usize> {
        match (self.nulls, self.iter.size_hint()) {
            (Nulls::Read, (least, Some(most))) if least == most => Some(most),
            _ => None,
        }
    }
}

pub(crate) fn visit_entries<'de, 'a, V: Visitor<'de>>(
    iter: impl Iterator<Item = Entry<'a>>,
    nulls: Nulls,
    visitor: V,
) -> Result<V::Value, ReadError> {
    let mut access = Entries {
        iter,
        nulls,
        passed: 0,
        current: None,
    };
    let value = visitor.visit_map(&mut access)?;
    if access.advance().is_none() {
        Ok(value)
    } else {
        Err(ReadError::invalid_length(
            access.passed.saturating_add(access.iter.count()),
            &"fewer elements in map",
        ))
    }
}

pub(crate) struct Fields<'a> {
    pub(crate) format: Format,
    pub(crate) entries: Vec<Entry<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unread {
    Reported,
    Kept,
}

impl Fields<'_> {
    pub(crate) fn read_struct<'de, V: Visitor<'de>>(
        &mut self,
        declared: &'static [&'static str],
        unread: Unread,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        let own: Vec<_> = self
            .entries
            .extract_if(.., |(key, _)| {
                declared.contains(&key.as_ref()) && !key.starts_with(FLATTENED)
            })
            .collect();
        visitor.visit_map(StructAccess {
            entries: own.into_iter(),
            flattened: declared.iter(),
            fields: self,
            unread,
            current: None,
        })
    }
}

struct StructAccess<'a, 'f> {
    entries: vec::IntoIter<Entry<'a>>,
    flattened: slice::Iter<'static, &'static str>,
    fields: &'f mut Fields<'a>,
    unread: Unread,
    current: Option<Entry<'a>>,
}

impl<'de> MapAccess<'de> for StructAccess<'_, '_> {
    type Error = ReadError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, ReadError> {
        loop {
            self.current = self.entries.find(|(_, value)| !value.is_null());
            if let Some((key, _)) = &self.current {
                return seed.deserialize(Key(key)).map(Some);
            }
            if let Some(field) = (self.flattened).find(|field| field.starts_with(FLATTENED)) {
                return seed.deserialize(Key(field)).map(Some);
            }
            if self.unread == Unread::Kept || self.fields.entries.is_empty() {
                return Ok(None);
            }
            self.entries = mem::take(&mut self.fields.entries).into_iter();
        }
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, ReadError> {
        match self.current.take() {
            Some((key, value)) => seed
                .deserialize(Reader(DataValueRef::of(value)))
                .map_err(|error| error.at_key(&key)),
            None => seed.deserialize(Rest(self.fields)),
        }
    }
}

struct Rest<'a, 'f>(&'f mut Fields<'a>);

impl<'de> Deserializer<'de> for Rest<'_, '_> {
    type Error = ReadError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ReadError> {
        visit_entries(
            mem::take(&mut self.0.entries).into_iter(),
            Nulls::Read,
            visitor,
        )
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        if name == HELD {
            return visitor.visit_newtype_struct(self);
        }
        self.0.read_struct(fields, Unread::Kept, visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        let entry = self
            .0
            .entries
            .extract_if(.., |(key, _)| variants.contains(&key.as_ref()))
            .next();
        let (name, value) =
            entry.ok_or_else(|| ReadError::custom("no key of a flattened enum is present"))?;
        visitor.visit_enum(Chosen::entry(name, DataValueRef::of(value)))
    }

    fn deserialize_option<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, ReadError> {
        Err(ReadError::custom("a flattened field cannot be optional"))
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        if name == HELD {
            let entries = mem::take(&mut self.0.entries);
            let rest = DataValueRef::of(Source::Rest(&entries, self.0.format));
            return visitor.visit_some(Reader(rest));
        }
        visitor.visit_newtype_struct(self)
    }

    fn is_human_readable(&self) -> bool {
        self.0.format == Format::Json
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map identifier ignored_any
    }
}
