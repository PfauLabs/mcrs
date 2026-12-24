use std::fmt;

use serde::de::{DeserializeOwned, Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::buffered::Buffered;
use crate::buffered_deserializer::BufferedDeserializer;

#[derive(Debug)]
pub struct BufferedFields {
    entries: Vec<(String, Buffered)>,
    human_readable: bool,
}

impl BufferedFields {
    pub fn new(human_readable: bool) -> Self {
        Self {
            entries: Vec::new(),
            human_readable,
        }
    }

    pub fn insert(&mut self, key: String, value: Buffered) {
        if matches!(value, Buffered::Unit | Buffered::Absent) {
            self.take(&key);
        } else if let Some(entry) = self.entries.iter_mut().find(|(name, _)| *name == key) {
            entry.1 = value;
        } else {
            self.entries.push((key, value));
        }
    }

    pub fn get(&self, key: &str) -> Option<&Buffered> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub fn take(&mut self, key: &str) -> Option<Buffered> {
        let at = self.entries.iter().position(|(name, _)| name == key)?;
        Some(self.entries.remove(at).1)
    }

    pub fn read<T: DeserializeOwned, E: Error>(&self, key: &str) -> Result<Option<T>, E> {
        self.get(key)
            .map(|value| {
                T::deserialize(BufferedDeserializer::new(
                    value.clone(),
                    self.human_readable,
                ))
            })
            .transpose()
    }

    #[must_use]
    pub fn subset(&self, keys: &[&str]) -> Self {
        Self {
            entries: self
                .entries
                .iter()
                .filter(|(name, _)| keys.contains(&name.as_str()))
                .cloned()
                .collect(),
            human_readable: self.human_readable,
        }
    }

    pub fn into_deserializer<E>(self) -> BufferedDeserializer<E> {
        let entries = self
            .entries
            .into_iter()
            .map(|(key, value)| (Buffered::Str(key), value))
            .collect();
        BufferedDeserializer::new(Buffered::Map(entries), self.human_readable)
    }
}

struct Fields {
    human_readable: bool,
}

impl<'de> Visitor<'de> for Fields {
    type Value = BufferedFields;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a map")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<BufferedFields, A::Error> {
        let mut fields = BufferedFields::new(self.human_readable);
        while let Some((key, value)) = map.next_entry()? {
            fields.insert(key, value);
        }
        Ok(fields)
    }
}

impl<'de> Deserialize<'de> for BufferedFields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let human_readable = deserializer.is_human_readable();
        deserializer.deserialize_map(Fields { human_readable })
    }
}
