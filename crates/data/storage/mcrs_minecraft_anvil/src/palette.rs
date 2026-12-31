use std::borrow::Cow;
use std::fmt;

use serde::de::{DeserializeSeed, Error, MapAccess, Visitor};
use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use smallvec::SmallVec;

type Span = (u32, u32);

#[inline]
fn slice(text: &str, span: Span) -> &str {
    &text[span.0 as usize..(span.0 + span.1) as usize]
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BlockStateList {
    text: String,
    entries: Vec<Entry>,
    props: Vec<(Span, Span)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    name: Span,
    props: Span,
}

impl BlockStateList {
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<(&str, ListedProperties<'_>)> {
        let entry = self.entries.get(index)?;
        let start = entry.props.0 as usize;
        let props = self.props.get(start..start + entry.props.1 as usize)?;
        Some((
            slice(&self.text, entry.name),
            ListedProperties {
                text: &self.text,
                props,
            },
        ))
    }

    fn push_str(&mut self, value: &str) -> Span {
        let start = self.text.len() as u32;
        self.text.push_str(value);
        (start, value.len() as u32)
    }

    pub(crate) fn push<'p>(
        &mut self,
        name: &str,
        properties: impl IntoIterator<Item = (&'p str, &'p str)>,
    ) {
        let name = self.push_str(name);
        let start = self.props.len() as u32;
        for (key, value) in properties {
            let key = self.push_str(key);
            let value = self.push_str(value);
            self.props.push((key, value));
        }
        let props = (start, self.props.len() as u32 - start);
        self.entries.push(Entry { name, props });
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ListedProperties<'a> {
    text: &'a str,
    props: &'a [(Span, Span)],
}

impl<'a> ListedProperties<'a> {
    pub(crate) fn is_empty(&self) -> bool {
        self.props.is_empty()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.props
            .iter()
            .map(|&(k, v)| (slice(self.text, k), slice(self.text, v)))
    }
}

type Text<'a> = Cow<'a, str>;

#[derive(Debug, Clone, Copy)]
pub struct Properties<'a>(&'a [(Text<'a>, Text<'a>)]);

impl<'a> Properties<'a> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.iter().find(|&(k, _)| k == key).map(|(_, v)| v)
    }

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

impl Serialize for BlockStateList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.len()))?;
        for (name, properties) in (0..self.len()).filter_map(|index| self.get(index)) {
            if properties.is_empty() {
                seq.serialize_element(name)?;
            } else {
                seq.serialize_element(&BlockState {
                    id: name,
                    properties,
                })?;
            }
        }
        seq.end()
    }
}

struct BlockState<'a> {
    id: &'a str,
    properties: ListedProperties<'a>,
}

impl Serialize for BlockState<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("BlockState", 2)?;
        state.serialize_field("id", self.id)?;
        state.serialize_field("properties", &self.properties)?;
        state.end()
    }
}

impl Serialize for ListedProperties<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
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
