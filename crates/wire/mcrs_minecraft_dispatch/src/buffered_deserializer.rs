use std::marker::PhantomData;
use std::vec;

use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt_serde::ArrayKind;
use serde::de::{
    self, DeserializeSeed, EnumAccess, IntoDeserializer, MapAccess, SeqAccess, Unexpected,
    VariantAccess, Visitor,
};
use serde::{Deserializer, forward_to_deserialize_any};

use crate::buffered::Buffered;
use crate::buffered_view::whole;

pub struct BufferedDeserializer<E> {
    value: Buffered,
    human_readable: bool,
    error: PhantomData<fn() -> E>,
}

impl<E> BufferedDeserializer<E> {
    pub fn new(value: Buffered, human_readable: bool) -> Self {
        Self {
            value,
            human_readable,
            error: PhantomData,
        }
    }

    #[must_use]
    pub fn text(value: Buffered) -> Self {
        Self {
            value,
            human_readable: true,
            error: PhantomData,
        }
    }
}

struct Items<E> {
    iter: vec::IntoIter<Buffered>,
    human_readable: bool,
    error: PhantomData<fn() -> E>,
}

impl<'de, E: de::Error> SeqAccess<'de> for Items<E> {
    type Error = E;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, E> {
        match self.iter.next() {
            Some(item) => seed
                .deserialize(BufferedDeserializer::new(item, self.human_readable))
                .map(Some),
            None => Ok(None),
        }
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

struct Entries<E> {
    iter: vec::IntoIter<(Buffered, Buffered)>,
    value: Option<Buffered>,
    human_readable: bool,
    error: PhantomData<fn() -> E>,
}

impl<'de, E: de::Error> MapAccess<'de> for Entries<E> {
    type Error = E;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, E> {
        match self.iter.next() {
            Some((key, value)) => {
                self.value = Some(value);
                seed.deserialize(BufferedDeserializer::new(key, self.human_readable))
                    .map(Some)
            }
            None => Ok(None),
        }
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, E> {
        let value = self
            .value
            .take()
            .ok_or_else(|| E::custom("value is missing"))?;
        seed.deserialize(BufferedDeserializer::new(value, self.human_readable))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}

fn elements(kind: ArrayKind, payload: &[u8]) -> Vec<Buffered> {
    match kind {
        ArrayKind::Byte => payload
            .iter()
            .map(|&byte| Buffered::I8(i8::from_be_bytes([byte])))
            .collect(),
        ArrayKind::Int => (payload.as_chunks().0.iter())
            .map(|&chunk| Buffered::I32(i32::from_be_bytes(chunk)))
            .collect(),
        ArrayKind::Long => (payload.as_chunks().0.iter())
            .map(|&chunk| Buffered::I64(i64::from_be_bytes(chunk)))
            .collect(),
    }
}

struct ArrayVariant<E> {
    kind: ArrayKind,
    payload: Vec<u8>,
    human_readable: bool,
    error: PhantomData<fn() -> E>,
}

impl<'de, E: de::Error> EnumAccess<'de> for ArrayVariant<E> {
    type Error = E;
    type Variant = Self;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self), E> {
        let name = <&str as IntoDeserializer<'de, E>>::into_deserializer(self.kind.variant());
        Ok((seed.deserialize(name)?, self))
    }
}

impl<'de, E: de::Error> VariantAccess<'de> for ArrayVariant<E> {
    type Error = E;

    fn unit_variant(self) -> Result<(), E> {
        Err(E::invalid_type(
            Unexpected::NewtypeVariant,
            &"a unit variant",
        ))
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, E> {
        seed.deserialize(BufferedDeserializer::new(
            Buffered::Array(self.kind, self.payload),
            self.human_readable,
        ))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value, E> {
        Err(E::invalid_type(
            Unexpected::NewtypeVariant,
            &"a tuple variant",
        ))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, E> {
        Err(E::invalid_type(
            Unexpected::NewtypeVariant,
            &"a struct variant",
        ))
    }
}

struct EntryVariant<E> {
    name: Buffered,
    value: Buffered,
    human_readable: bool,
    error: PhantomData<fn() -> E>,
}

impl<'de, E: de::Error> EnumAccess<'de> for EntryVariant<E> {
    type Error = E;
    type Variant = EntryValue<E>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, EntryValue<E>), E> {
        let variant =
            seed.deserialize(BufferedDeserializer::new(self.name, self.human_readable))?;
        let value = EntryValue {
            value: self.value,
            human_readable: self.human_readable,
            error: PhantomData,
        };
        Ok((variant, value))
    }
}

struct EntryValue<E> {
    value: Buffered,
    human_readable: bool,
    error: PhantomData<fn() -> E>,
}

impl<'de, E: de::Error> VariantAccess<'de> for EntryValue<E> {
    type Error = E;

    fn unit_variant(self) -> Result<(), E> {
        match self.value {
            Buffered::Unit | Buffered::Absent => Ok(()),
            _ => Err(E::invalid_type(
                Unexpected::NewtypeVariant,
                &"a unit variant",
            )),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, E> {
        seed.deserialize(BufferedDeserializer::new(self.value, self.human_readable))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, E> {
        BufferedDeserializer::<E>::new(self.value, self.human_readable).deserialize_seq(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, E> {
        BufferedDeserializer::<E>::new(self.value, self.human_readable)
            .deserialize_struct("", fields, visitor)
    }
}

macro_rules! integers {
    ($($method:ident $(=> $visit:ident($int:ty) from $variant:ident)?),* $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
            match self.value {
                Buffered::F64(value) if self.human_readable => match whole(value) {
                    Some(value) => visitor.visit_i64(value),
                    None => visitor.visit_f64(value),
                },
                $(Buffered::$variant(value) if !self.human_readable => visitor.$visit(value as $int),)?
                _ => self.deserialize_any(visitor),
            }
        }
    )*};
}

impl<'de, E: de::Error> Deserializer<'de> for BufferedDeserializer<E> {
    type Error = E;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        let human_readable = self.human_readable;
        match self.value {
            Buffered::Unit => visitor.visit_unit(),
            Buffered::Absent => visitor.visit_none(),
            Buffered::Present(inner) => {
                visitor.visit_some(BufferedDeserializer::new(*inner, human_readable))
            }
            Buffered::Bool(value) => visitor.visit_bool(value),
            Buffered::I8(value) => visitor.visit_i8(value),
            Buffered::I16(value) => visitor.visit_i16(value),
            Buffered::I32(value) => visitor.visit_i32(value),
            Buffered::I64(value) => visitor.visit_i64(value),
            Buffered::U8(value) => visitor.visit_u8(value),
            Buffered::U16(value) => visitor.visit_u16(value),
            Buffered::U32(value) => visitor.visit_u32(value),
            Buffered::U64(value) => visitor.visit_u64(value),
            Buffered::F32(value) => visitor.visit_f32(value),
            Buffered::F64(value) => visitor.visit_f64(value),
            Buffered::Char(value) => visitor.visit_char(value),
            Buffered::Str(value) => visitor.visit_string(value),
            Buffered::Bytes(value) => visitor.visit_byte_buf(value),
            Buffered::Array(kind, payload) => {
                BufferedDeserializer::new(Buffered::Seq(elements(kind, &payload)), human_readable)
                    .deserialize_any(visitor)
            }
            Buffered::Seq(items) => {
                let length = items.len();
                let mut access = Items {
                    iter: items.into_iter(),
                    human_readable,
                    error: PhantomData,
                };
                let value = visitor.visit_seq(&mut access)?;
                match access.iter.len() {
                    0 => Ok(value),
                    _ => Err(E::invalid_length(length, &"fewer elements in sequence")),
                }
            }
            Buffered::Map(entries) => {
                let length = entries.len();
                let mut access = Entries {
                    iter: entries.into_iter(),
                    value: None,
                    human_readable,
                    error: PhantomData,
                };
                let value = visitor.visit_map(&mut access)?;
                match access.iter.len() {
                    0 => Ok(value),
                    _ => Err(E::invalid_length(length, &"fewer elements in map")),
                }
            }
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        mut self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, E> {
        self.value.drop_null_fields(self.human_readable);
        self.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        match self.value {
            Buffered::Unit | Buffered::Absent => visitor.visit_none(),
            Buffered::Present(inner) => {
                visitor.visit_some(BufferedDeserializer::new(*inner, self.human_readable))
            }
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, E> {
        let human_readable = self.human_readable;
        match self.value {
            Buffered::Array(kind, payload) if name == NBT_ARRAY_TAG => {
                visitor.visit_enum(ArrayVariant {
                    kind,
                    payload,
                    human_readable,
                    error: PhantomData,
                })
            }
            value => visitor.visit_newtype_struct(BufferedDeserializer::new(value, human_readable)),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, E> {
        let human_readable = self.human_readable;
        let other = match self.value {
            Buffered::Str(name) => {
                return visitor.visit_enum(
                    <String as IntoDeserializer<'de, E>>::into_deserializer(name),
                );
            }
            Buffered::Map(entries) => match <[(Buffered, Buffered); 1]>::try_from(entries) {
                Ok([(name, value)]) => {
                    return visitor.visit_enum(EntryVariant {
                        name,
                        value,
                        human_readable,
                        error: PhantomData,
                    });
                }
                Err(entries) => Buffered::Map(entries),
            },
            other => other,
        };
        Err(E::custom(format_args!(
            "expected a name or a map of one entry, found {other:?}"
        )))
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        if self.human_readable {
            return self.deserialize_any(visitor);
        }
        match self.value {
            Buffered::I8(value) => visitor.visit_bool(value != 0),
            Buffered::I16(value) => visitor.visit_bool(value != 0),
            Buffered::I32(value) => visitor.visit_bool(value != 0),
            Buffered::I64(value) => visitor.visit_bool(value != 0),
            _ => self.deserialize_any(visitor),
        }
    }

    integers! {
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_u8 => visit_u8(u8) from I8,
        deserialize_u16 => visit_u16(u16) from I16,
        deserialize_u32 => visit_u32(u32) from I32,
        deserialize_u64 => visit_u64(u64) from I64,
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        match self.value {
            Buffered::Bytes(value) | Buffered::Array(_, value) => visitor.visit_byte_buf(value),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_unit()
    }

    fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    forward_to_deserialize_any! {
        i128 u128 f32 f64 char str string unit unit_struct seq
        tuple tuple_struct map identifier
    }
}
