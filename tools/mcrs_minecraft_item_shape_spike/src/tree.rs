use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use serde_json::Value as Json;

#[derive(Clone, Debug)]
pub enum Tree {
    Map(Vec<(String, Tree)>),
    List(Vec<Tree>),
    Bool(bool),
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    ByteArray(Vec<i8>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Json,
    Nbt,
}

impl Tree {
    pub fn get(&self, key: &str) -> Option<&Tree> {
        match self {
            Tree::Map(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        Some(match self {
            Tree::Byte(value) => f64::from(*value),
            Tree::Short(value) => f64::from(*value),
            Tree::Int(value) => f64::from(*value),
            Tree::Long(value) => *value as f64,
            Tree::Float(value) => f64::from(*value),
            Tree::Double(value) => *value,
            _ => return None,
        })
    }

    pub fn as_i64(&self) -> Option<i64> {
        Some(match self {
            Tree::Byte(value) => i64::from(*value),
            Tree::Short(value) => i64::from(*value),
            Tree::Int(value) => i64::from(*value),
            Tree::Long(value) => *value,
            _ => return None,
        })
    }

    pub fn items(&self) -> Option<Vec<Tree>> {
        match self {
            Tree::List(items) => Some(items.clone()),
            Tree::ByteArray(items) => Some(items.iter().map(|value| Tree::Byte(*value)).collect()),
            Tree::IntArray(items) => Some(items.iter().map(|value| Tree::Int(*value)).collect()),
            Tree::LongArray(items) => Some(items.iter().map(|value| Tree::Long(*value)).collect()),
            _ => None,
        }
    }
}

pub fn from_json(json: &Json) -> Result<Tree, String> {
    Ok(match json {
        Json::Bool(value) => Tree::Bool(*value),
        Json::Number(number) => match number.as_i64() {
            Some(value) => Tree::Long(value),
            None => Tree::Double(number.as_f64().ok_or("number")?),
        },
        Json::String(value) => Tree::Str(value.clone()),
        Json::Array(items) => Tree::List(items.iter().map(from_json).collect::<Result<_, _>>()?),
        Json::Object(map) => Tree::Map(
            map.iter()
                .map(|(key, value)| Ok((key.clone(), from_json(value)?)))
                .collect::<Result<_, String>>()?,
        ),
        Json::Null => return Err("null".into()),
    })
}

pub fn to_json(tree: &Tree) -> Json {
    match tree {
        Tree::Map(entries) => Json::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), to_json(value)))
                .collect(),
        ),
        Tree::List(items) => Json::Array(items.iter().map(to_json).collect()),
        Tree::Bool(value) => Json::Bool(*value),
        Tree::Float(value) => Json::from(f64::from(*value)),
        Tree::Double(value) => Json::from(*value),
        Tree::Str(value) => Json::String(value.clone()),
        other => match other.items() {
            Some(items) => Json::Array(items.iter().map(to_json).collect()),
            None => Json::from(other.as_i64().unwrap_or_default()),
        },
    }
}

pub fn json_matches(written: &Tree, expected: &Json) -> bool {
    match (written, expected) {
        (Tree::Map(entries), Json::Object(map)) => {
            entries.len() == map.len()
                && entries.iter().all(|(key, value)| {
                    map.get(key).is_some_and(|other| json_matches(value, other))
                })
        }
        (Tree::Bool(a), Json::Bool(b)) => a == b,
        (Tree::Str(a), Json::String(b)) => a == b,
        (Tree::Float(a), Json::Number(b)) => {
            b.is_f64() && b.as_f64().is_some_and(|b| b as f32 == *a)
        }
        (Tree::Double(a), Json::Number(b)) => b.is_f64() && b.as_f64() == Some(*a),
        (_, Json::Array(items)) => written.items().is_some_and(|mine| {
            mine.len() == items.len() && mine.iter().zip(items).all(|(x, y)| json_matches(x, y))
        }),
        (_, Json::Number(b)) => {
            !b.is_f64() && written.as_i64().is_some() && written.as_i64() == b.as_i64()
        }
        _ => false,
    }
}

pub fn to_nbt(tree: &Tree) -> NbtTag {
    match tree {
        Tree::Map(entries) => NbtTag::Compound(NbtCompound {
            child_tags: entries
                .iter()
                .map(|(key, value)| (key.clone(), to_nbt(value)))
                .collect(),
        }),
        Tree::List(items) => NbtTag::List(items.iter().map(to_nbt).collect()),
        Tree::Bool(value) => NbtTag::Byte(i8::from(*value)),
        Tree::Byte(value) => NbtTag::Byte(*value),
        Tree::Short(value) => NbtTag::Short(*value),
        Tree::Int(value) => NbtTag::Int(*value),
        Tree::Long(value) => NbtTag::Long(*value),
        Tree::Float(value) => NbtTag::Float(*value),
        Tree::Double(value) => NbtTag::Double(*value),
        Tree::Str(value) => NbtTag::String(value.clone()),
        Tree::ByteArray(values) => {
            NbtTag::ByteArray(values.iter().map(|value| *value as u8).collect())
        }
        Tree::IntArray(values) => NbtTag::IntArray(values.clone()),
        Tree::LongArray(values) => NbtTag::LongArray(values.clone()),
    }
}

pub fn from_nbt(tag: &NbtTag) -> Tree {
    match tag {
        NbtTag::Compound(compound) => Tree::Map(
            compound
                .child_tags
                .iter()
                .map(|(key, value)| (key.clone(), from_nbt(value)))
                .collect(),
        ),
        NbtTag::List(items) => Tree::List(items.iter().map(from_nbt).collect()),
        NbtTag::Byte(value) => Tree::Byte(*value),
        NbtTag::Short(value) => Tree::Short(*value),
        NbtTag::Int(value) => Tree::Int(*value),
        NbtTag::Long(value) => Tree::Long(*value),
        NbtTag::Float(value) => Tree::Float(*value),
        NbtTag::Double(value) => Tree::Double(*value),
        NbtTag::String(value) => Tree::Str(value.clone()),
        NbtTag::ByteArray(values) => {
            Tree::ByteArray(values.iter().map(|value| *value as i8).collect())
        }
        NbtTag::IntArray(values) => Tree::IntArray(values.clone()),
        NbtTag::LongArray(values) => Tree::LongArray(values.clone()),
        NbtTag::End => Tree::Map(Vec::new()),
    }
}

pub fn json_to_nbt_tree(tree: &Tree) -> Tree {
    match tree {
        Tree::Bool(value) => Tree::Byte(i8::from(*value)),
        Tree::Long(value) => {
            if let Ok(byte) = i8::try_from(*value) {
                Tree::Byte(byte)
            } else if let Ok(short) = i16::try_from(*value) {
                Tree::Short(short)
            } else if let Ok(int) = i32::try_from(*value) {
                Tree::Int(int)
            } else {
                Tree::Long(*value)
            }
        }
        Tree::Double(value) => {
            if value.fract() == 0.0 && value.abs() < 9.2e18 {
                json_to_nbt_tree(&Tree::Long(*value as i64))
            } else if f64::from(*value as f32) == *value {
                Tree::Float(*value as f32)
            } else {
                Tree::Double(*value)
            }
        }
        Tree::List(items) => Tree::List(items.iter().map(json_to_nbt_tree).collect()),
        Tree::Map(entries) => Tree::Map(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), json_to_nbt_tree(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub fn hash(tree: &Tree) -> u32 {
    let mut bytes = Vec::new();
    match tree {
        Tree::Map(entries) => {
            let mut pairs: Vec<(u32, u32)> = entries
                .iter()
                .map(|(key, value)| (hash(&Tree::Str(key.clone())), hash(value)))
                .collect();
            pairs.sort_unstable();
            bytes.push(0x02);
            for (key, value) in pairs {
                bytes.extend(key.to_le_bytes());
                bytes.extend(value.to_le_bytes());
            }
            bytes.push(0x03);
        }
        Tree::List(items) => {
            bytes.push(0x04);
            for item in items {
                bytes.extend(hash(item).to_le_bytes());
            }
            bytes.push(0x05);
        }
        Tree::Byte(value) => bytes.extend([0x06, *value as u8]),
        Tree::Short(value) => {
            bytes.push(0x07);
            bytes.extend(value.to_le_bytes());
        }
        Tree::Int(value) => {
            bytes.push(0x08);
            bytes.extend(value.to_le_bytes());
        }
        Tree::Long(value) => {
            bytes.push(0x09);
            bytes.extend(value.to_le_bytes());
        }
        Tree::Float(value) => {
            bytes.push(0x0A);
            bytes.extend(value.to_bits().to_le_bytes());
        }
        Tree::Double(value) => {
            bytes.push(0x0B);
            bytes.extend(value.to_bits().to_le_bytes());
        }
        Tree::Str(value) => {
            let units: Vec<u16> = value.encode_utf16().collect();
            bytes.push(0x0C);
            bytes.extend((units.len() as u32).to_le_bytes());
            for unit in units {
                bytes.extend(unit.to_le_bytes());
            }
        }
        Tree::Bool(value) => bytes.extend([0x0D, u8::from(*value)]),
        Tree::ByteArray(values) => {
            bytes.push(0x0E);
            bytes.extend(values.iter().map(|value| *value as u8));
            bytes.push(0x0F);
        }
        Tree::IntArray(values) => {
            bytes.push(0x10);
            for value in values {
                bytes.extend(value.to_le_bytes());
            }
            bytes.push(0x11);
        }
        Tree::LongArray(values) => {
            bytes.push(0x12);
            for value in values {
                bytes.extend(value.to_le_bytes());
            }
            bytes.push(0x13);
        }
    }
    crc32c(&bytes)
}

fn crc32c(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x82F6_3B78
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

pub fn parse_json(text: &str) -> Result<Tree, String> {
    let mut reader = serde_json::Deserializer::from_str(text);
    let tree = <JsonTree as serde::Deserialize>::deserialize(&mut reader)
        .map_err(|error| error.to_string())?;
    reader.end().map_err(|error| error.to_string())?;
    Ok(tree.0)
}

struct JsonTree(Tree);

struct JsonVisitor;

impl<'de> serde::Deserialize<'de> for JsonTree {
    fn deserialize<D: serde::Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        reader.deserialize_any(JsonVisitor).map(JsonTree)
    }
}

impl<'de> serde::de::Visitor<'de> for JsonVisitor {
    type Value = Tree;

    fn expecting(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
        formatter.write_str("a JSON value other than null")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Tree, E> {
        Ok(Tree::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Tree, E> {
        Ok(Tree::Long(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Tree, E> {
        Ok(i64::try_from(value).map_or(Tree::Double(value as f64), Tree::Long))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Tree, E> {
        Ok(Tree::Double(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Tree, E> {
        Ok(Tree::Str(value.to_owned()))
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut items: A) -> Result<Tree, A::Error> {
        let mut list = Vec::new();
        while let Some(JsonTree(item)) = items.next_element()? {
            list.push(item);
        }
        Ok(Tree::List(list))
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut entries: A) -> Result<Tree, A::Error> {
        let mut map = Vec::new();
        while let Some((key, JsonTree(value))) = entries.next_entry::<String, JsonTree>()? {
            map.push((key, value));
        }
        Ok(Tree::Map(map))
    }
}
