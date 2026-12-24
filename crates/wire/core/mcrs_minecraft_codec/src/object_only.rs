use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_dispatch::MapFormDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ObjectOnly<T>(pub T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ObjectOnly<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T> {
            human_readable: bool,
            object: PhantomData<T>,
        }

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = ObjectOnly<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapFormDeserializer::new(map, self.human_readable)).map(ObjectOnly)
            }
        }

        let human_readable = d.is_human_readable();
        d.deserialize_map(ObjectVisitor {
            human_readable,
            object: PhantomData,
        })
    }
}
