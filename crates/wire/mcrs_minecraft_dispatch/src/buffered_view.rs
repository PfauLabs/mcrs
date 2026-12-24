use serde::de::{Error as _, value};
use serde::{Deserialize, Deserializer};

use crate::buffered::Buffered;
use crate::buffered_deserializer::BufferedDeserializer;

#[derive(Debug, Clone, PartialEq)]
pub struct BufferedView {
    value: Buffered,
    human_readable: bool,
}

impl<'de> Deserialize<'de> for BufferedView {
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

impl BufferedView {
    pub fn text(value: Buffered) -> Self {
        Self {
            value,
            human_readable: true,
        }
    }

    pub fn binary(value: Buffered) -> Self {
        Self {
            value,
            human_readable: false,
        }
    }

    fn part(&self, value: &Buffered) -> Self {
        Self {
            value: value.clone(),
            human_readable: self.human_readable,
        }
    }

    pub fn value(&self) -> &Buffered {
        &self.value
    }

    pub fn is_human_readable(&self) -> bool {
        self.human_readable
    }

    pub fn deserializer(&self) -> BufferedDeserializer<value::Error> {
        BufferedDeserializer::new(self.value.clone(), self.human_readable)
    }

    pub fn is_map(&self) -> bool {
        matches!(self.value, Buffered::Map(_))
    }

    pub fn get(&self, name: &str) -> Option<Self> {
        self.entries()?
            .filter(|(key, _)| *key == name)
            .last()
            .map(|(_, value)| value)
            .filter(|value| !matches!(value.value, Buffered::Unit | Buffered::Absent))
    }

    pub fn entries(&self) -> Option<impl Iterator<Item = (&str, Self)>> {
        let Buffered::Map(entries) = &self.value else {
            return None;
        };
        Some(entries.iter().filter_map(|(key, value)| match key {
            Buffered::Str(key) => Some((key.as_str(), self.part(value))),
            _ => None,
        }))
    }

    pub fn items(&self) -> Option<impl ExactSizeIterator<Item = Self>> {
        let Buffered::Seq(items) = &self.value else {
            return None;
        };
        Some(items.iter().map(|item| self.part(item)))
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            Buffered::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn integer(&self) -> Option<i64> {
        match self.value {
            Buffered::Bool(value) => Some(i64::from(value)),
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

fn whole(value: f64) -> Option<i64> {
    const BOUND: f64 = 9_223_372_036_854_775_808.0;
    (value.fract() == 0.0 && (-BOUND..BOUND).contains(&value)).then_some(value as i64)
}
