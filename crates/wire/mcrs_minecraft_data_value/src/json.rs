use std::collections::BTreeMap;
use std::fmt;

use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag, fold_duplicate_keys};
use mcrs_minecraft_nbt_serde::whole;
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const MAX_SIZE_HINT: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Signed(i64),
    Unsigned(u64),
    Float(f64),
    String(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn integer(&self) -> Option<i64> {
        match *self {
            Self::Signed(value) => Some(value),
            Self::Unsigned(value) => i64::try_from(value).ok(),
            Self::Float(value) => whole(value),
            _ => None,
        }
    }

    pub(crate) fn float(&self) -> Option<f64> {
        match *self {
            Self::Signed(value) => Some(value as f64),
            Self::Unsigned(value) => Some(value as f64),
            Self::Float(value) => Some(value),
            _ => None,
        }
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(value) => serializer.serialize_bool(*value),
            Self::Signed(value) => serializer.serialize_i64(*value),
            Self::Unsigned(value) => serializer.serialize_u64(*value),
            Self::Float(value) => serializer.serialize_f64(*value),
            Self::String(value) => serializer.serialize_str(value),
            Self::List(items) => serializer.collect_seq(items),
            Self::Map(entries) => {
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

struct Capture;

impl<'de> Visitor<'de> for Capture {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Json, E> {
        Ok(Json::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Json, E> {
        Ok(Json::Signed(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Json, E> {
        Ok(Json::Unsigned(value))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Json, E> {
        Ok(Json::Float(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Json, E> {
        Ok(Json::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Json, E> {
        Ok(Json::String(value))
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_none<E>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Json, D::Error> {
        Json::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_SIZE_HINT));
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Json::List(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(0).min(MAX_SIZE_HINT));
        while let Some(entry) = map.next_entry()? {
            entries.push(entry);
        }
        Ok(Json::Map(fold_duplicate_keys(entries)))
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Capture)
    }
}

pub trait FreeNbt {
    fn narrow(&mut self);
}

pub fn free_nbt<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + FreeNbt,
{
    let json = deserializer.is_human_readable();
    let mut value = T::deserialize(deserializer)?;
    if json {
        value.narrow();
    }
    Ok(value)
}

impl FreeNbt for NbtTag {
    fn narrow(&mut self) {
        match self {
            Self::Long(value) => *self = narrowest_integer(*value),
            Self::Double(value) => *self = narrowest_number(*value),
            Self::List(items) => items.narrow(),
            Self::Compound(compound) => compound.narrow(),
            _ => {}
        }
    }
}

impl FreeNbt for NbtCompound {
    fn narrow(&mut self) {
        for (_, value) in &mut self.child_tags {
            value.narrow();
        }
    }
}

impl<T: FreeNbt> FreeNbt for Option<T> {
    fn narrow(&mut self) {
        if let Some(value) = self {
            value.narrow();
        }
    }
}

impl<T: FreeNbt> FreeNbt for Vec<T> {
    fn narrow(&mut self) {
        for value in self {
            value.narrow();
        }
    }
}

impl<K, T: FreeNbt> FreeNbt for BTreeMap<K, T> {
    fn narrow(&mut self) {
        for value in self.values_mut() {
            value.narrow();
        }
    }
}

fn narrowest_integer(value: i64) -> NbtTag {
    if let Ok(value) = i8::try_from(value) {
        NbtTag::Byte(value)
    } else if let Ok(value) = i16::try_from(value) {
        NbtTag::Short(value)
    } else if let Ok(value) = i32::try_from(value) {
        NbtTag::Int(value)
    } else {
        NbtTag::Long(value)
    }
}

fn narrowest_number(value: f64) -> NbtTag {
    if value.fract() == 0.0 && (-9223372036854775808.0..9223372036854775808.0).contains(&value) {
        narrowest_integer(value as i64)
    } else if f64::from(value as f32) == value {
        NbtTag::float(value as f32)
    } else {
        NbtTag::double(value)
    }
}
