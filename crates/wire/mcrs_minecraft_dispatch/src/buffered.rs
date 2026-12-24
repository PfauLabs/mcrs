use std::fmt;

use mcrs_minecraft_nbt::NBT_ARRAY_TAG;
use mcrs_minecraft_nbt_serde::ArrayKind;
use serde::de::{self, DeserializeSeed, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor};
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone, PartialEq)]
pub enum Buffered {
    Unit,
    Absent,
    Present(Box<Buffered>),
    Bool(bool),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    F64(f64),
    Char(char),
    Str(String),
    Bytes(Vec<u8>),
    Array(ArrayKind, Vec<u8>),
    Seq(Vec<Buffered>),
    Map(Vec<(Buffered, Buffered)>),
}

impl Buffered {
    pub(crate) fn drop_null_fields(&mut self, human_readable: bool) {
        if human_readable && let Self::Map(entries) = self {
            entries.retain(|(_, value)| !value.is_null());
        }
    }

    pub(crate) fn is_null(&self) -> bool {
        matches!(self, Self::Unit | Self::Absent)
    }
}

impl<'de> Deserialize<'de> for Buffered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_newtype_struct(NBT_ARRAY_TAG, Capture)
    }
}

struct Capture;

struct ArrayPayload(ArrayKind);

impl<'de> DeserializeSeed<'de> for ArrayPayload {
    type Value = Vec<u8>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<u8>, D::Error> {
        deserializer.deserialize_byte_buf(self)
    }
}

impl<'de> Visitor<'de> for ArrayPayload {
    type Value = Vec<u8>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("the payload of an NBT array")
    }

    fn visit_bytes<E>(self, value: &[u8]) -> Result<Vec<u8>, E> {
        Ok(value.to_vec())
    }

    fn visit_byte_buf<E>(self, value: Vec<u8>) -> Result<Vec<u8>, E> {
        Ok(value)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u8>, A::Error> {
        let mut payload = Vec::new();
        match self.0 {
            ArrayKind::Byte => {
                while let Some(value) = seq.next_element::<i16>()? {
                    let byte = i8::try_from(value)
                        .map(i8::cast_unsigned)
                        .or_else(|_| u8::try_from(value))
                        .map_err(|_| {
                            de::Error::invalid_value(
                                de::Unexpected::Signed(value.into()),
                                &"a byte of an NBT array",
                            )
                        })?;
                    payload.push(byte);
                }
            }
            ArrayKind::Int => {
                while let Some(value) = seq.next_element::<i32>()? {
                    payload.extend(value.to_be_bytes());
                }
            }
            ArrayKind::Long => {
                while let Some(value) = seq.next_element::<i64>()? {
                    payload.extend(value.to_be_bytes());
                }
            }
        }
        Ok(payload)
    }
}

macro_rules! capture_scalars {
    ($($method:ident($ty:ty) => $variant:ident),* $(,)?) => {$(
        fn $method<E>(self, value: $ty) -> Result<Buffered, E> {
            Ok(Buffered::$variant(value))
        }
    )*};
}

impl<'de> Visitor<'de> for Capture {
    type Value = Buffered;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("any value")
    }

    capture_scalars! {
        visit_bool(bool) => Bool,
        visit_i8(i8) => I8,
        visit_i16(i16) => I16,
        visit_i32(i32) => I32,
        visit_i64(i64) => I64,
        visit_u8(u8) => U8,
        visit_u16(u16) => U16,
        visit_u32(u32) => U32,
        visit_u64(u64) => U64,
        visit_f32(f32) => F32,
        visit_f64(f64) => F64,
        visit_char(char) => Char,
    }

    fn visit_str<E>(self, value: &str) -> Result<Buffered, E> {
        Ok(Buffered::Str(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Buffered, E> {
        Ok(Buffered::Str(value))
    }

    fn visit_bytes<E>(self, value: &[u8]) -> Result<Buffered, E> {
        Ok(Buffered::Bytes(value.to_vec()))
    }

    fn visit_byte_buf<E>(self, value: Vec<u8>) -> Result<Buffered, E> {
        Ok(Buffered::Bytes(value))
    }

    fn visit_unit<E>(self) -> Result<Buffered, E> {
        Ok(Buffered::Unit)
    }

    fn visit_none<E>(self) -> Result<Buffered, E> {
        Ok(Buffered::Absent)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Buffered, D::Error> {
        Ok(Buffered::Present(Box::new(Buffered::deserialize(
            deserializer,
        )?)))
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> Result<Buffered, D::Error> {
        deserializer.deserialize_any(Capture)
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Buffered, A::Error> {
        let (kind, payload): (ArrayKind, _) = data.variant()?;
        Ok(Buffered::Array(
            kind,
            payload.newtype_variant_seed(ArrayPayload(kind))?,
        ))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Buffered, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Buffered::Seq(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Buffered, A::Error> {
        let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0).min(4096));
        while let Some(entry) = map.next_entry()? {
            entries.push(entry);
        }
        Ok(Buffered::Map(entries))
    }
}

pub(crate) fn whole(value: f64) -> Option<i64> {
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    (value.fract() == 0.0 && (-BOUND..BOUND).contains(&value)).then_some(value as i64)
}
