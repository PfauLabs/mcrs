use std::fmt;

use serde::de::{Deserialize, Deserializer, Visitor};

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

struct Place<'p, T>(&'p mut Slot<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for Place<'_, T> {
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
        deserializer.deserialize_option(Place(&mut slot))?;
        Ok(slot)
    }

    #[inline(always)]
    fn deserialize_in_place<D: Deserializer<'de>>(
        deserializer: D,
        place: &mut Self,
    ) -> Result<(), D::Error> {
        deserializer.deserialize_option(Place(place))
    }
}
