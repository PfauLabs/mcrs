use core::fmt;

use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::Deserialize;
use serde::Deserializer;
use serde::de;
use serde::de::MapAccess;
use serde::de::SeqAccess;
use serde::de::Visitor;

pub(crate) enum LenientValue {
    Absent,
    NotANumber,
    Tag(NbtTag),
}

impl<'de> Deserialize<'de> for LenientValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(LenientVisitor)
    }
}

pub(crate) struct LenientVisitor;

impl<'de> Visitor<'de> for LenientVisitor {
    type Value = LenientValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a saved value")
    }

    fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(LenientValue::Absent)
    }

    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(LenientValue::Absent)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(LenientValue::NotANumber)
    }

    fn visit_i8<E: de::Error>(self, value: i8) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Byte(value)))
    }

    fn visit_i16<E: de::Error>(self, value: i16) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Short(value)))
    }

    fn visit_i32<E: de::Error>(self, value: i32) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Int(value)))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(
            i32::try_from(value).map_or(NbtTag::Long(value), NbtTag::Int),
        ))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(
            i64::try_from(value).map_or(LenientValue::NotANumber, |value| {
                LenientValue::Tag(i32::try_from(value).map_or(NbtTag::Long(value), NbtTag::Int))
            }),
        )
    }

    fn visit_f32<E: de::Error>(self, value: f32) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Float(value)))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::Double(value)))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(LenientValue::Tag(NbtTag::String(value.into())))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
        <NbtTag as Deserialize>::deserialize(de::value::SeqAccessDeserializer::new(seq))
            .map(LenientValue::Tag)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        <NbtTag as Deserialize>::deserialize(de::value::MapAccessDeserializer::new(map))
            .map(LenientValue::Tag)
    }

    fn visit_enum<A: de::EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
        <NbtTag as Deserialize>::deserialize(de::value::EnumAccessDeserializer::new(data))
            .map(LenientValue::Tag)
    }
}
