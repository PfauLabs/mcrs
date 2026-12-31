use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_nbt::BigEndian;
use serde::de::{Deserialize, Deserializer, Error, SeqAccess, Visitor};

use crate::error::MISMATCH;
use crate::nbt_array::{ArrayKind, ArrayVisitor, NBT_LIST_TAG, nbt_array};
use crate::read::item;

#[derive(Clone, Debug, Default)]
pub struct Slot<T> {
    present: bool,
    value: T,
}

impl<T> Slot<T> {
    #[inline]
    pub fn get(&self) -> Option<&T> {
        self.present.then_some(&self.value)
    }
}

struct SlotPlace<'p, T>(&'p mut Slot<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for SlotPlace<'_, T> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an optional value")
    }

    #[inline(always)]
    fn visit_none<E>(self) -> Result<(), E> {
        self.0.present = false;
        Ok(())
    }

    #[inline(always)]
    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        self.0.present = true;
        T::deserialize_in_place(deserializer, &mut self.0.value)
    }
}

impl<'de, T: Deserialize<'de> + Default> Deserialize<'de> for Slot<T> {
    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut slot = Self::default();
        deserializer.deserialize_option(SlotPlace(&mut slot))?;
        Ok(slot)
    }

    #[inline(always)]
    fn deserialize_in_place<D: Deserializer<'de>>(
        deserializer: D,
        place: &mut Self,
    ) -> Result<(), D::Error> {
        deserializer.deserialize_option(SlotPlace(place))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Longs<'a>(pub BigEndian<'a, 8>);

struct BorrowedLongs;

impl<'de> ArrayVisitor<'de> for BorrowedLongs {
    type Value = Longs<'de>;

    fn visit_array<E: Error>(self, _: ArrayKind, _: &[u8]) -> Result<Longs<'de>, E> {
        Err(E::custom(MISMATCH))
    }

    #[inline(always)]
    fn visit_borrowed_array<E: Error>(
        self,
        kind: ArrayKind,
        payload: &'de [u8],
    ) -> Result<Longs<'de>, E> {
        match kind {
            ArrayKind::Long => Ok(Longs(payload.as_chunks().0.into())),
            _ => Err(E::custom(MISMATCH)),
        }
    }

    fn visit_other<D: Deserializer<'de>>(self, _: D) -> Result<Longs<'de>, D::Error> {
        Err(D::Error::custom(MISMATCH))
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Longs<'a> {
    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        nbt_array(deserializer, BorrowedLongs)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LongVec(pub Vec<i64>);

struct LongPlace<'p>(&'p mut Vec<i64>);

impl<'de> ArrayVisitor<'de> for LongPlace<'_> {
    type Value = ();

    #[inline(always)]
    fn visit_array<E: Error>(self, kind: ArrayKind, payload: &[u8]) -> Result<(), E> {
        if kind != ArrayKind::Long {
            return Err(E::custom(MISMATCH));
        }
        self.0.clear();
        self.0
            .extend(BigEndian::<8>::from(payload.as_chunks().0).iter());
        Ok(())
    }

    fn visit_other<D: Deserializer<'de>>(self, value: D) -> Result<(), D::Error> {
        Vec::deserialize_in_place(value, self.0)
    }
}

impl<'de> Deserialize<'de> for LongVec {
    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut words = Vec::new();
        nbt_array(deserializer, LongPlace(&mut words))?;
        Ok(Self(words))
    }

    #[inline(always)]
    fn deserialize_in_place<D: Deserializer<'de>>(
        deserializer: D,
        place: &mut Self,
    ) -> Result<(), D::Error> {
        nbt_array(deserializer, LongPlace(&mut place.0))
    }
}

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

impl<'de, T: Deserialize<'de>> Deserialize<'de> for List<'de, T> {
    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_newtype_struct(NBT_LIST_TAG, ListVisitor(PhantomData))
    }
}
