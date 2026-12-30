use std::fmt;
use std::marker::PhantomData;

use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{
    DeserializeSeed, Error as _, IgnoredAny, IntoDeserializer, MapAccess, SeqAccess, Visitor,
};
use serde::{Deserialize, Deserializer};

use crate::data_kind::DataKind;
use crate::data_value_ref::DataValueRef;
use crate::fields::HELD;
use crate::node::{Format, Node};
use crate::read_error::ReadError;

pub trait ReadHeld<'de>: Deserialize<'de> {
    fn read_held<A: SeqAccess<'de>>(held: Held<A>) -> Result<Self, A::Error>;

    fn read_root(root: DataValueRef<'_>) -> Result<Self, ReadError> {
        Self::deserialize(root.into_deserializer())
    }
}

pub struct Held<A> {
    kind: DataKind,
    reads: A,
}

impl<'de, A: SeqAccess<'de>> Held<A> {
    pub fn kind(&self) -> DataKind {
        self.kind
    }

    pub fn read<T: Deserialize<'de>>(&mut self) -> Result<T, A::Error> {
        self.read_seed(PhantomData)
    }

    pub(crate) fn read_seed<S: DeserializeSeed<'de>>(
        &mut self,
        seed: S,
    ) -> Result<S::Value, A::Error> {
        self.reads
            .next_element_seed(seed)?
            .ok_or_else(|| A::Error::custom("a held value has no end"))
    }

    pub fn has_key(&mut self, key: &str) -> Result<bool, A::Error> {
        if self.kind == DataKind::Map {
            self.read_seed(HasKey(key))
        } else {
            Ok(false)
        }
    }

    pub(crate) fn text_at(&mut self, key: &str) -> Result<Option<String>, A::Error> {
        if self.kind == DataKind::Map {
            self.read_seed(TextAt(key))
        } else {
            Ok(None)
        }
    }
}

struct TextAt<'a>(&'a str);

impl<'de> DeserializeSeed<'de> for TextAt<'_> {
    type Value = Option<String>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for TextAt<'_> {
    type Value = Option<String>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut text = None;
        while let Some(key) = map.next_key::<String>()? {
            if key == self.0 {
                text = Some(map.next_value()?);
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(text)
    }
}

struct HasKey<'a>(&'a str);

impl<'de> DeserializeSeed<'de> for HasKey<'_> {
    type Value = bool;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<bool, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for HasKey<'_> {
    type Value = bool;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        let mut found = false;
        while let Some((key, _)) = map.next_entry::<String, IgnoredAny>()? {
            found |= key == self.0;
        }
        Ok(found)
    }
}

pub fn read_held<'de, T: ReadHeld<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    let format = Format::of(&deserializer);
    deserializer.deserialize_newtype_struct(
        HELD,
        Root {
            format,
            read: PhantomData,
        },
    )
}

struct Root<T> {
    format: Format,
    read: PhantomData<fn() -> T>,
}

impl<T> Root<T> {
    fn hold<'de, D: Deserializer<'de>>(self, deserializer: D) -> Result<T, D::Error>
    where
        T: ReadHeld<'de>,
    {
        let node = Node::hold(deserializer, self.format)?;
        T::read_root(DataValueRef::new(&node)).map_err(D::Error::custom)
    }
}

macro_rules! hold_scalars {
    ($($method:ident: $ty:ty),* $(,)?) => {$(
        fn $method<E: serde::de::Error>(self, value: $ty) -> Result<T, E> {
            self.hold(value.into_deserializer())
        }
    )*};
}

impl<'de, T: ReadHeld<'de>> Visitor<'de> for Root<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, deserializer: D) -> Result<T, D::Error> {
        self.hold(deserializer)
    }

    fn visit_some<D: Deserializer<'de>>(self, held: D) -> Result<T, D::Error> {
        held.deserialize_tuple_struct(HELD, 0, Nested(PhantomData))
    }

    hold_scalars! {
        visit_bool: bool,
        visit_i8: i8,
        visit_i16: i16,
        visit_i32: i32,
        visit_i64: i64,
        visit_u8: u8,
        visit_u16: u16,
        visit_u32: u32,
        visit_u64: u64,
        visit_f32: f32,
        visit_f64: f64,
        visit_str: &str,
        visit_string: String,
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<T, E> {
        self.hold(().into_deserializer())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<T, A::Error> {
        self.hold(SeqAccessDeserializer::new(seq))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
        self.hold(MapAccessDeserializer::new(map))
    }
}

struct Nested<T>(PhantomData<fn() -> T>);

impl<'de, T: ReadHeld<'de>> Visitor<'de> for Nested<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a held value")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut reads: A) -> Result<T, A::Error> {
        let kind = (reads.next_element::<u8>()?)
            .and_then(DataKind::of_code)
            .ok_or_else(|| A::Error::custom("a held value states its kind"))?;
        T::read_held(Held { kind, reads })
    }
}
