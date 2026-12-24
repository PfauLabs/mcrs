use std::{mem, slice, vec};

use serde::de::{DeserializeSeed, MapAccess, Visitor};

use crate::node::{Format, Node};
use crate::read_error::ReadError;
use crate::reader::{Key, Reader};
use crate::rest::Rest;

pub(crate) const HELD: &str = "(held fields)";
const FLATTENED: &str = "(flattened) ";

pub(crate) struct Fields {
    pub(crate) format: Format,
    pub(crate) entries: Vec<(String, Node)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unread {
    Reported,
    Kept,
}

impl Fields {
    pub(crate) fn read_struct<'de, V: Visitor<'de>>(
        &mut self,
        declared: &'static [&'static str],
        unread: Unread,
        visitor: V,
    ) -> Result<V::Value, ReadError> {
        let own: Vec<_> = self
            .entries
            .extract_if(.., |(key, _)| {
                declared.contains(&key.as_str()) && !key.starts_with(FLATTENED)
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

struct StructAccess<'a> {
    entries: vec::IntoIter<(String, Node)>,
    flattened: slice::Iter<'static, &'static str>,
    fields: &'a mut Fields,
    unread: Unread,
    current: Option<(String, Node)>,
}

impl<'de> MapAccess<'de> for StructAccess<'_> {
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
                .deserialize(Reader(value))
                .map_err(|error| error.at_key(key)),
            None => seed.deserialize(Rest(self.fields)),
        }
    }
}
