use std::collections::BTreeMap;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(untagged)]
enum Entry {
    Text(String),
    Other(IgnoredAny),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Entries {
    Object(BTreeMap<String, Entry>),
    Other(IgnoredAny),
}

pub fn text_entries<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, String>>, D::Error> {
    let Entries::Object(entries) = Entries::deserialize(deserializer)? else {
        return Ok(None);
    };
    Ok(Some(
        entries
            .into_iter()
            .filter_map(|(key, value)| match value {
                Entry::Text(text) => Some((key, text)),
                Entry::Other(_) => None,
            })
            .collect(),
    ))
}
