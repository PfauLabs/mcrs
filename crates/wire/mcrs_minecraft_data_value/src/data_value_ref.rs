use std::borrow::Cow;

use mcrs_minecraft_nbt::{Error, Number, TagRef, TextRef};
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

    pub(crate) fn entry_iter(
        self,
    ) -> Option<EntryIter<'a, impl ExactSizeIterator<Item = (TextRef<'a>, TagRef<'a>)>>> {
        match self.source {
            Source::Json(Json::Map(entries)) => Some(EntryIter::Json(entries.iter(), self.hidden)),
            Source::Nbt(TagRef::Compound(compound)) => {
                Some(EntryIter::Nbt(compound.iter(), self.hidden))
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
                TagRef::Byte(_)
                | TagRef::Short(_)
                | TagRef::Int(_)
                | TagRef::Long(_)
                | TagRef::Float(_)
                | TagRef::Double(_) => DataKind::Number,
                TagRef::String(_) => DataKind::String,
                TagRef::ByteArray(_)
                | TagRef::IntArray(_)
                | TagRef::LongArray(_)
                | TagRef::List(_) => DataKind::List,
                TagRef::Compound(_) => DataKind::Map,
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
        if self.hidden.is_some_and(|hidden| hidden.hides(key)) {
            return None;
        }
        if let Source::Nbt(tag) = self.source {
            return Some(Self::of(Source::Nbt(tag.as_compound()?.get(key)?)));
        }
        self.entries()?
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value)
            .filter(|value| value.kind() != DataKind::Null)
    }

    #[must_use]
    pub fn entries(self) -> Option<impl Iterator<Item = (Cow<'a, str>, Self)>> {
        Some(
            self.entry_iter()?
                .map(|(key, value)| (key, Self::of(value))),
        )
    }

    #[must_use]
    pub fn items(self) -> Option<impl ExactSizeIterator<Item = Self>> {
        Some(self.item_iter()?.map(Self::of))
    }

    pub(crate) fn item_iter(self) -> Option<Items<'a, impl ExactSizeIterator<Item = TagRef<'a>>>> {
        Some(match self.source {
            Source::Json(Json::List(items)) => Items::Json(items.iter()),
            Source::Nbt(TagRef::List(items)) => Items::Nbt(items.iter()),
            Source::Nbt(TagRef::ByteArray(bytes)) => Items::Bytes(bytes.iter()),
            Source::Nbt(TagRef::IntArray(values)) => Items::Ints(values.as_chunks().iter()),
            Source::Nbt(TagRef::LongArray(values)) => Items::Longs(values.as_chunks().iter()),
            _ => return None,
        })
    }

    #[must_use]
    pub fn as_str(self) -> Option<Cow<'a, str>> {
        match self.source {
            Source::Json(Json::String(text)) => Some(text.into()),
            Source::Nbt(TagRef::String(text)) => Some(text.as_str()),
            _ => None,
        }
    }

    #[must_use]
    pub fn integer(self) -> Option<i64> {
        match self.source {
            Source::Json(json) => json.integer(),
            Source::Nbt(TagRef::Byte(value)) => Some(value.into()),
            Source::Nbt(TagRef::Short(value)) => Some(value.into()),
            Source::Nbt(TagRef::Int(value)) => Some(value.into()),
            Source::Nbt(TagRef::Long(value)) => Some(value),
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
            Source::Nbt(TagRef::Float(value)) => Some(value.into()),
            Source::Nbt(TagRef::Double(value)) => Some(value),
            _ => self.integer().map(|value| value as f64),
        }
    }

    #[must_use]
    pub fn as_nbt(self) -> Option<TagRef<'a>> {
        match self.source {
            Source::Nbt(tag) => Some(tag),
            Source::Json(_) | Source::ArrayElement(_) | Source::Rest(..) => None,
        }
    }
}

impl<'a, T: Into<TagRef<'a>>> From<T> for DataValueRef<'a> {
    fn from(tag: T) -> Self {
        Self::of(Source::Nbt(tag.into()))
    }
}
