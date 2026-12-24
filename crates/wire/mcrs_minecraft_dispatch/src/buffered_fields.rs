use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::buffered::Buffered;
use crate::buffered_deserializer::BufferedDeserializer;
use crate::buffered_view::BufferedView;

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

    #[must_use]
    pub fn is_human_readable(&self) -> bool {
        self.human_readable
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

    #[must_use]
    pub fn get(&self, key: &str) -> Option<BufferedView<'_>> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| BufferedView::new(value, self.human_readable))
    }

    pub fn take(&mut self, key: &str) -> Option<Buffered> {
        self.entries
            .extract_if(.., |(name, _)| name == key)
            .next()
            .map(|(_, value)| value)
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
