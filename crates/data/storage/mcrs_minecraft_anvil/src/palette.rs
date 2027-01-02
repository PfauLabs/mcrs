use std::borrow::Cow;
use std::fmt;

use serde::de::{DeserializeSeed, Error, MapAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use smallvec::SmallVec;

#[derive(Debug)]
pub(crate) struct NamedEntry {
    name: Box<str>,
    properties: Box<[NamedProperty]>,
}

#[derive(Debug)]
struct NamedProperty {
    key: Box<str>,
    value: Box<str>,
}

impl NamedEntry {
    pub(crate) fn new(name: &str, properties: &[(&str, &str)]) -> Self {
        Self {
            name: name.into(),
            properties: properties
                .iter()
                .map(|&(key, value)| NamedProperty {
                    key: key.into(),
                    value: value.into(),
                })
                .collect(),
        }
    }
}

type Text<'a> = Cow<'a, str>;

#[derive(Debug, Clone, Copy)]
pub struct Properties<'a>(&'a [(Text<'a>, Text<'a>)]);

impl<'a> Properties<'a> {
    pub fn iter(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.0.iter().map(|(k, v)| (&**k, &**v))
    }
}

pub(crate) struct PaletteEntry<'a> {
    pub(crate) name: Text<'a>,
    properties: SmallVec<[(Text<'a>, Text<'a>); 8]>,
}

impl PaletteEntry<'_> {
    pub(crate) fn properties(&self) -> Properties<'_> {
        Properties(&self.properties)
    }
}

pub trait PaletteLookup<V> {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<V>;
}

impl Serialize for NamedEntry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.properties.is_empty() {
            return serializer.serialize_str(&self.name);
        }
        let mut state = serializer.serialize_struct("BlockState", 2)?;
        state.serialize_field("id", &self.name)?;
        state.serialize_field("properties", &NamedProperties(&self.properties))?;
        state.end()
    }
}

struct NamedProperties<'a>(&'a [NamedProperty]);

impl Serialize for NamedProperties<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(
            self.0
                .iter()
                .map(|property| (&property.key, &property.value)),
        )
    }
}

impl<'de> Deserialize<'de> for PaletteEntry<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(EntryVisitor)
    }
}

struct EntryVisitor;

impl<'de> Visitor<'de> for EntryVisitor {
    type Value = PaletteEntry<'de>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a block state or a biome name")
    }

    fn visit_borrowed_str<E: Error>(self, name: &'de str) -> Result<PaletteEntry<'de>, E> {
        Ok(PaletteEntry {
            name: Cow::Borrowed(name),
            properties: SmallVec::new(),
        })
    }

    fn visit_str<E: Error>(self, name: &str) -> Result<PaletteEntry<'de>, E> {
        Ok(PaletteEntry {
            name: Cow::Owned(name.to_owned()),
            properties: SmallVec::new(),
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<PaletteEntry<'de>, A::Error> {
        let mut name = None;
        let mut properties = SmallVec::new();
        while let Some(field) = map.next_key::<Field>()? {
            match field {
                Field::Id => name = Some(map.next_value_seed(TextVisitor)?),
                Field::Properties => map.next_value_seed(PropertiesSeed(&mut properties))?,
            }
        }
        Ok(PaletteEntry {
            name: name.ok_or_else(|| A::Error::missing_field("id"))?,
            properties,
        })
    }
}

enum Field {
    Id,
    Properties,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(FieldVisitor)
    }
}

struct FieldVisitor;

impl Visitor<'_> for FieldVisitor {
    type Value = Field;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("`id` or `properties`")
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Field, E> {
        match value {
            "id" => Ok(Field::Id),
            "properties" => Ok(Field::Properties),
            _ => Err(E::unknown_field(value, &["id", "properties"])),
        }
    }
}

struct TextVisitor;

impl<'de> DeserializeSeed<'de> for TextVisitor {
    type Value = Text<'de>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Text<'de>, D::Error> {
        deserializer.deserialize_str(self)
    }
}

impl<'de> Visitor<'de> for TextVisitor {
    type Value = Text<'de>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a string")
    }

    fn visit_borrowed_str<E: Error>(self, value: &'de str) -> Result<Text<'de>, E> {
        Ok(Cow::Borrowed(value))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Text<'de>, E> {
        Ok(Cow::Owned(value.to_owned()))
    }
}

struct PropertiesSeed<'p, 'de>(&'p mut SmallVec<[(Text<'de>, Text<'de>); 8]>);

impl<'de> DeserializeSeed<'de> for PropertiesSeed<'_, 'de> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for PropertiesSeed<'_, 'de> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a property map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key_seed(TextVisitor)? {
            let value = map.next_value_seed(TextVisitor)?;
            self.0.push((key, value));
        }
        Ok(())
    }
}
