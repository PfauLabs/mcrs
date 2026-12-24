use serde::de::{Error as _, value};
use serde::{Deserialize, Deserializer};

use crate::buffered::Buffered;
use crate::buffered_deserializer::BufferedDeserializer;

#[derive(Debug, Clone, PartialEq)]
pub struct BufferedValue {
    value: Buffered,
    human_readable: bool,
}

impl BufferedValue {
    #[must_use]
    pub fn into_struct_deserializer<E>(mut self) -> BufferedDeserializer<E> {
        self.value.drop_null_fields(self.human_readable);
        BufferedDeserializer::new(self.value, self.human_readable)
    }

    #[must_use]
    pub fn view(&self) -> BufferedView<'_> {
        BufferedView::new(&self.value, self.human_readable)
    }
}

impl<'de> Deserialize<'de> for BufferedValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let human_readable = deserializer.is_human_readable();
        match Buffered::deserialize(deserializer)? {
            Buffered::Unit | Buffered::Absent => Err(D::Error::custom("null is not a value")),
            value => Ok(Self {
                value,
                human_readable,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BufferedView<'a> {
    value: &'a Buffered,
    human_readable: bool,
}

impl<'a> BufferedView<'a> {
    pub(crate) fn new(value: &'a Buffered, human_readable: bool) -> Self {
        Self {
            value,
            human_readable,
        }
    }

    #[must_use]
    pub fn text(value: &'a Buffered) -> Self {
        Self {
            value,
            human_readable: true,
        }
    }

    #[must_use]
    pub fn value(self) -> &'a Buffered {
        self.value
    }

    #[must_use]
    pub fn is_human_readable(self) -> bool {
        self.human_readable
    }

    #[must_use]
    pub fn deserializer(self) -> BufferedDeserializer<value::Error> {
        BufferedDeserializer::new(self.value.clone(), self.human_readable)
    }

    #[must_use]
    pub fn is_map(self) -> bool {
        matches!(self.value, Buffered::Map(_))
    }

    #[must_use]
    pub fn get(self, name: &str) -> Option<Self> {
        self.entries()?
            .filter(|(key, _)| *key == name)
            .last()
            .map(|(_, value)| value)
            .filter(|value| !matches!(value.value, Buffered::Unit | Buffered::Absent))
    }

    #[must_use]
    pub fn entries(self) -> Option<impl Iterator<Item = (&'a str, Self)>> {
        let Buffered::Map(entries) = self.value else {
            return None;
        };
        Some(entries.iter().filter_map(move |(key, value)| match key {
            Buffered::Str(key) => Some((key.as_str(), Self { value, ..self })),
            _ => None,
        }))
    }

    #[must_use]
    pub fn items(self) -> Option<impl ExactSizeIterator<Item = Self>> {
        let Buffered::Seq(items) = self.value else {
            return None;
        };
        Some(items.iter().map(move |value| Self { value, ..self }))
    }

    #[must_use]
    pub fn as_str(self) -> Option<&'a str> {
        match self.value {
            Buffered::Str(text) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub fn integer(self) -> Option<i64> {
        match *self.value {
            Buffered::I8(value) => Some(i64::from(value)),
            Buffered::I16(value) => Some(i64::from(value)),
            Buffered::I32(value) => Some(i64::from(value)),
            Buffered::I64(value) => Some(value),
            Buffered::U8(value) => Some(i64::from(value)),
            Buffered::U16(value) => Some(i64::from(value)),
            Buffered::U32(value) => Some(i64::from(value)),
            Buffered::U64(value) => i64::try_from(value).ok(),
            Buffered::F64(value) if self.human_readable => whole(value),
            _ => None,
        }
    }
}

pub(crate) fn whole(value: f64) -> Option<i64> {
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    (value.fract() == 0.0 && (-BOUND..BOUND).contains(&value)).then_some(value as i64)
}
