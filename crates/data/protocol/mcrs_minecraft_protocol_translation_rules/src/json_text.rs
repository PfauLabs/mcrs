use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::{self, Formatter};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const WRAPPER: &str = "";

struct Json<'a>(&'a NbtTag);

pub fn text_to_json(text: &NbtTag) -> Result<String, serde_json::Error> {
    serde_json::to_string(&Json(text))
}

#[must_use]
pub fn json_to_text(json: &str) -> Option<NbtTag> {
    let Parsed(tag) = serde_json::from_str(json).ok()?;
    Some(tag)
}

struct Parsed(NbtTag);

impl<'de> Deserialize<'de> for Parsed {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TagVisitor).map(Parsed)
    }
}

struct TagVisitor;

impl<'de> Visitor<'de> for TagVisitor {
    type Value = NbtTag;

    fn expecting(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value other than null")
    }

    fn visit_bool<E>(self, flag: bool) -> Result<NbtTag, E> {
        Ok(NbtTag::Byte(i8::from(flag)))
    }

    fn visit_i64<E>(self, int: i64) -> Result<NbtTag, E> {
        Ok(i32::try_from(int).map_or(NbtTag::Long(int), NbtTag::Int))
    }

    fn visit_u64<E: de::Error>(self, int: u64) -> Result<NbtTag, E> {
        match i64::try_from(int) {
            Ok(int) => self.visit_i64(int),
            Err(_) => self.visit_f64(int as f64),
        }
    }

    fn visit_f64<E>(self, double: f64) -> Result<NbtTag, E> {
        Ok(NbtTag::Double(double))
    }

    fn visit_str<E>(self, text: &str) -> Result<NbtTag, E> {
        Ok(NbtTag::String(text.to_string()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut values: A) -> Result<NbtTag, A::Error> {
        let mut list = Vec::new();
        while let Some(Parsed(tag)) = values.next_element()? {
            list.push(tag);
        }
        Ok(NbtTag::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<NbtTag, A::Error> {
        let mut sorted = BTreeMap::new();
        while let Some((name, field)) = fields.next_entry()? {
            if let Some(Parsed(tag)) = field {
                sorted.insert(name, tag);
            }
        }
        Ok(NbtTag::Compound(NbtCompound {
            child_tags: sorted.into_iter().collect(),
        }))
    }
}

impl Serialize for Json<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            NbtTag::Byte(flag) => serializer.serialize_bool(*flag != 0),
            NbtTag::List(list) => serializer.collect_seq(list.iter().map(Json)),
            NbtTag::Compound(compound) => match compound.child_tags.as_slice() {
                [(name, tag)] if name == WRAPPER => Json(tag).serialize(serializer),
                fields => {
                    serializer.collect_map(fields.iter().map(|(name, tag)| (name, Json(tag))))
                }
            },
            tag => Serialize::serialize(tag, serializer),
        }
    }
}
