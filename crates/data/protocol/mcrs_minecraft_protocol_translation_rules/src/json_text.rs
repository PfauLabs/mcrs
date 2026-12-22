use alloc::string::String;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_text::field_name::WITH;
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value;

const WRAPPER: &str = "";
const BOOLEANS: [&str; 6] = [
    "bold",
    "italic",
    "underlined",
    "strikethrough",
    "obfuscated",
    "interpret",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bytes {
    Numbers,
    Booleans,
    BooleanElements,
}

struct Json<'a> {
    tag: &'a NbtTag,
    bytes: Bytes,
}

pub fn text_to_json(text: &NbtTag) -> Result<String, serde_json::Error> {
    serde_json::to_string(&Json {
        tag: text,
        bytes: Bytes::Numbers,
    })
}

#[must_use]
pub fn json_to_text(json: &str) -> Option<NbtTag> {
    serde_json::from_str(json).ok().and_then(tag)
}

fn tag(value: Value) -> Option<NbtTag> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(flag) => NbtTag::Byte(i8::from(flag)),
        Value::Number(number) => match number.as_i64() {
            Some(int) => i32::try_from(int).map_or(NbtTag::Long(int), NbtTag::Int),
            None => NbtTag::Double(number.as_f64()?),
        },
        Value::String(text) => NbtTag::String(text),
        Value::Array(values) => NbtTag::List(values.into_iter().map(tag).collect::<Option<_>>()?),
        Value::Object(fields) => {
            let mut compound = NbtCompound::new();
            for (name, value) in fields {
                compound.child_tags.push((name, tag(value)?));
            }
            NbtTag::Compound(compound)
        }
    })
}

impl Serialize for Json<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.tag {
            NbtTag::Byte(byte) if self.bytes == Bytes::Booleans => {
                serializer.serialize_bool(*byte != 0)
            }
            NbtTag::List(list) => {
                let bytes = match self.bytes {
                    Bytes::BooleanElements => Bytes::Booleans,
                    Bytes::Numbers | Bytes::Booleans => Bytes::Numbers,
                };
                let mut seq = serializer.serialize_seq(Some(list.len()))?;
                for tag in list {
                    seq.serialize_element(&Json { tag, bytes })?;
                }
                seq.end()
            }
            NbtTag::Compound(compound) => {
                if let [(name, tag)] = compound.child_tags.as_slice()
                    && name == WRAPPER
                {
                    let bytes = self.bytes;
                    return Json { tag, bytes }.serialize(serializer);
                }
                let mut map = serializer.serialize_map(Some(compound.child_tags.len()))?;
                for (name, tag) in &compound.child_tags {
                    let bytes = if name == WITH {
                        Bytes::BooleanElements
                    } else if BOOLEANS.contains(&name.as_str()) {
                        Bytes::Booleans
                    } else {
                        Bytes::Numbers
                    };
                    map.serialize_entry(name, &Json { tag, bytes })?;
                }
                map.end()
            }
            tag => Serialize::serialize(tag, serializer),
        }
    }
}
