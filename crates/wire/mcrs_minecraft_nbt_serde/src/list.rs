use std::fmt;
use std::marker::PhantomData;

use serde::de::value::BorrowedBytesDeserializer;
use serde::de::{self, Deserialize, DeserializeSeed, Error, SeqAccess, Visitor};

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
    fn visit_borrowed_bytes<E: Error>(self, list: &'de [u8]) -> Result<List<'de, T>, E> {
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

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<List<'de, T>, A::Error> {
        while items.next_element::<T>()?.is_some() {}
        match items.next_element::<&'de [u8]>()? {
            Some(list) => self.visit_borrowed_bytes(list),
            None => Err(A::Error::custom(MISMATCH)),
        }
    }
}

pub(crate) struct Lending<'de, V> {
    pub(crate) visitor: V,
    pub(crate) list: Option<&'de [u8]>,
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

impl<'de, T: Deserialize<'de>> Deserialize<'de> for List<'de, T> {
    #[inline(always)]
    fn deserialize<D: de::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_newtype_struct(NBT_LIST_TAG, ListVisitor(PhantomData))
    }
}
