use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt::{Error, Number};
use mcrs_minecraft_nbt_serde::NumberDeserializer;
use serde::de;
use serde::{Deserialize, Deserializer};

use crate::data_kind::DataKind;
use crate::json::{FreeNbt, Json, free_nbt};
use crate::node::{Format, Node};
use crate::read_error::ReadError;
use crate::reader::Reader;
use crate::source::{Element, EntryIter, Hidden, Items, Source};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataValueRef<'a> {
    pub(crate) source: Source<'a>,
    pub(crate) hidden: Option<&'a Hidden<'a>>,
}

impl<'a> DataValueRef<'a> {
    pub(crate) fn new(node: &'a Node) -> Self {
        Self::of(Source::of(node))
    }

    pub(crate) fn of(source: Source<'a>) -> Self {
        Self {
            source,
            hidden: None,
        }
    }

    pub(crate) fn format(self) -> Format {
        match self.source {
            Source::Json(_) => Format::Json,
            Source::Nbt(_) | Source::ArrayElement(_) => Format::Nbt,
            Source::Rest(_, format) => format,
        }
    }

    pub(crate) fn number(self) -> Option<NumberDeserializer<Error>> {
        match self.source {
            Source::Json(_) | Source::Rest(..) => None,
            Source::Nbt(tag) => tag.as_number().map(NumberDeserializer::new),
            Source::ArrayElement(element) => Some(NumberDeserializer::new(match element {
                Element::Byte(value) => Number::Byte(value),
                Element::Int(value) => Number::Int(value),
                Element::Long(value) => Number::Long(value),
            })),
        }
    }

    pub(crate) fn entry_iter(self) -> Option<EntryIter<'a>> {
        match self.source {
            Source::Json(Json::Map(entries)) => Some(EntryIter::Json(entries.iter(), self.hidden)),
            Source::Nbt(NbtTag::Compound(compound)) => {
                Some(EntryIter::Nbt(compound.child_tags.iter(), self.hidden))
            }
            Source::Rest(entries, _) => Some(EntryIter::Rest(entries.iter(), self.hidden)),
            _ => None,
        }
    }

    #[must_use]
    pub fn kind(self) -> DataKind {
        match self.source {
            Source::Json(json) => match json {
                Json::Null => DataKind::Null,
                Json::Bool(_) => DataKind::Bool,
                Json::Signed(_) | Json::Unsigned(_) | Json::Float(_) => DataKind::Number,
                Json::String(_) => DataKind::String,
                Json::List(_) => DataKind::List,
                Json::Map(_) => DataKind::Map,
            },
            Source::Nbt(tag) => match tag {
                NbtTag::End => DataKind::Null,
                NbtTag::Byte(_)
                | NbtTag::Short(_)
                | NbtTag::Int(_)
                | NbtTag::Long(_)
                | NbtTag::Float(_)
                | NbtTag::Double(_) => DataKind::Number,
                NbtTag::String(_) => DataKind::String,
                NbtTag::ByteArray(_)
                | NbtTag::IntArray(_)
                | NbtTag::LongArray(_)
                | NbtTag::List(_) => DataKind::List,
                NbtTag::Compound(_) => DataKind::Map,
            },
            Source::ArrayElement(_) => DataKind::Number,
            Source::Rest(..) => DataKind::Map,
        }
    }

    pub fn read<'de, T: Deserialize<'de>, E: de::Error>(self) -> Result<T, E> {
        T::deserialize(Reader(self)).map_err(E::custom)
    }

    pub fn read_free_nbt<'de, T: Deserialize<'de> + FreeNbt, E: de::Error>(self) -> Result<T, E> {
        free_nbt(self.into_deserializer()).map_err(E::custom)
    }

    #[must_use]
    pub fn into_deserializer<'de>(
        self,
    ) -> impl Deserializer<'de, Error = ReadError> + use<'a, 'de> {
        Reader(self)
    }

    #[must_use]
    pub fn get(self, key: &str) -> Option<Self> {
        self.entries()?
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value)
            .filter(|value| value.kind() != DataKind::Null)
    }

    #[must_use]
    pub fn entries(self) -> Option<impl Iterator<Item = (&'a str, Self)>> {
        Some(
            self.entry_iter()?
                .map(|(key, value)| (key, Self::of(value))),
        )
    }

    #[must_use]
    pub fn items(self) -> Option<impl ExactSizeIterator<Item = Self>> {
        Some(self.item_iter()?.map(Self::of))
    }

    pub(crate) fn item_iter(self) -> Option<Items<'a>> {
        Some(match self.source {
            Source::Json(Json::List(items)) => Items::Json(items.iter()),
            Source::Nbt(NbtTag::List(items)) => Items::Nbt(items.iter()),
            Source::Nbt(NbtTag::ByteArray(bytes)) => Items::Bytes(bytes.iter()),
            Source::Nbt(NbtTag::IntArray(values)) => Items::Ints(values.view().as_chunks().iter()),
            Source::Nbt(NbtTag::LongArray(values)) => {
                Items::Longs(values.view().as_chunks().iter())
            }
            _ => return None,
        })
    }

    #[must_use]
    pub fn as_str(self) -> Option<&'a str> {
        match self.source {
            Source::Json(Json::String(text)) => Some(text),
            Source::Nbt(NbtTag::String(text)) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub fn integer(self) -> Option<i64> {
        match self.source {
            Source::Json(json) => json.integer(),
            Source::Nbt(&NbtTag::Byte(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Short(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Int(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Long(value)) => Some(value),
            Source::Nbt(_) | Source::Rest(..) => None,
            Source::ArrayElement(Element::Byte(value)) => Some(value.into()),
            Source::ArrayElement(Element::Int(value)) => Some(value.into()),
            Source::ArrayElement(Element::Long(value)) => Some(value),
        }
    }

    #[must_use]
    pub fn float(self) -> Option<f64> {
        match self.source {
            Source::Json(json) => json.float(),
            Source::Nbt(&NbtTag::Float(value)) => Some(value.into()),
            Source::Nbt(&NbtTag::Double(value)) => Some(value),
            _ => self.integer().map(|value| value as f64),
        }
    }

    #[must_use]
    pub fn as_nbt(self) -> Option<&'a NbtTag> {
        match self.source {
            Source::Nbt(tag) => Some(tag),
            Source::Json(_) | Source::ArrayElement(_) | Source::Rest(..) => None,
        }
    }
}

impl<'a> From<&'a NbtTag> for DataValueRef<'a> {
    fn from(tag: &'a NbtTag) -> Self {
        Self::of(Source::Nbt(tag))
    }
}
