use mcrs_minecraft_nbt::BigEndian;
use serde::de::{Deserialize, Deserializer, Error};

use crate::error::MISMATCH;
use crate::nbt_array::{ArrayKind, ArrayVisitor, nbt_array};

#[derive(Clone, Copy, Debug)]
pub struct Longs<'a>(pub BigEndian<'a, 8>);

struct Borrowed;

impl<'de> ArrayVisitor<'de> for Borrowed {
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

impl<'de> Deserialize<'de> for Longs<'de> {
    #[inline(always)]
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        nbt_array(deserializer, Borrowed)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LongVec(pub Vec<i64>);

struct Place<'p>(&'p mut Vec<i64>);

impl<'de> ArrayVisitor<'de> for Place<'_> {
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
        nbt_array(deserializer, Place(&mut words))?;
        Ok(Self(words))
    }

    #[inline(always)]
    fn deserialize_in_place<D: Deserializer<'de>>(
        deserializer: D,
        place: &mut Self,
    ) -> Result<(), D::Error> {
        nbt_array(deserializer, Place(&mut place.0))
    }
}
