use core::fmt;
use core::marker::PhantomData;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

#[derive(Debug, Clone)]
pub struct KeyedFile<K, V>(pub Vec<KeyedEntry<K, V>>);

#[derive(Debug, Clone)]
pub struct KeyedEntry<K, V> {
    pub key: K,
    pub value: V,
}

impl<K, V> Default for KeyedFile<K, V> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

struct Entries<K, V>(PhantomData<KeyedFile<K, V>>);

impl<'de, K: Deserialize<'de> + PartialEq, V: Deserialize<'de>> Visitor<'de> for Entries<K, V> {
    type Value = KeyedFile<K, V>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a map of keys to values")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<KeyedFile<K, V>, A::Error> {
        let mut entries: Vec<KeyedEntry<K, V>> = Vec::new();
        while let Some((key, value)) = map.next_entry::<K, V>()? {
            match entries.iter_mut().find(|entry| entry.key == key) {
                Some(entry) => entry.value = value,
                None => entries.push(KeyedEntry { key, value }),
            }
        }
        Ok(KeyedFile(entries))
    }
}

impl<'de, K: Deserialize<'de> + PartialEq, V: Deserialize<'de>> Deserialize<'de>
    for KeyedFile<K, V>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Entries(PhantomData))
    }
}
