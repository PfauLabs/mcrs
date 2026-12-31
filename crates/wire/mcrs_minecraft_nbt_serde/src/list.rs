use std::fmt;
use std::marker::PhantomData;

use serde::de::{self, Deserialize, Visitor};

use crate::error::MISMATCH;
use crate::walk::item;

pub(crate) const NBT_LIST_TAG: &str = "__nbt_list";

#[derive(Debug)]
pub struct List<'a, T> {
    id: u8,
    count: usize,
    rest: &'a [u8],
    item: PhantomData<T>,
}

impl<T> Clone for List<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for List<'_, T> {}

impl<T> Default for List<'_, T> {
    fn default() -> Self {
        Self {
            id: 0,
            count: 0,
            rest: &[],
            item: PhantomData,
        }
    }
}

impl<'a, T: Deserialize<'a>> List<'a, T> {
    #[inline]
    pub fn len(self) -> usize {
        self.count
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.count == 0
    }

    #[inline(always)]
    pub fn iter(self) -> ListIter<'a, T> {
        ListIter(self)
    }
}

#[derive(Clone, Debug)]
pub struct ListIter<'a, T>(List<'a, T>);

impl<'a, T: Deserialize<'a>> Iterator for ListIter<'a, T> {
    type Item = T;

    #[inline(always)]
    fn next(&mut self) -> Option<T> {
        self.0.count = self.0.count.checked_sub(1)?;
        let (value, rest) = item(self.0.id, self.0.rest).ok()?;
        self.0.rest = rest;
        Some(value)
    }
}

struct ListVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for ListVisitor<T> {
    type Value = List<'de, T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list in the bytes of an NBT value")
    }

    #[inline(always)]
    fn visit_borrowed_bytes<E: de::Error>(self, list: &'de [u8]) -> Result<List<'de, T>, E> {
        let Some((&[id, a, b, c, d], rest)) = list.split_first_chunk() else {
            return Err(E::custom(MISMATCH));
        };
        let count = u32::from_be_bytes([a, b, c, d]) as usize;
        let mut unchecked = rest;
        for _ in 0..count {
            unchecked = match item::<T>(id, unchecked) {
                Ok((_, after)) => after,
                Err(error) => return Err(E::custom(error)),
            };
        }
        Ok(List {
            id,
            count,
            rest,
            item: PhantomData,
        })
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for List<'de, T> {
    #[inline(always)]
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_newtype_struct(NBT_LIST_TAG, ListVisitor(PhantomData))
    }
}
