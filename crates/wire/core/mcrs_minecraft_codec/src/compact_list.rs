use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::CompactList;

pub fn serialize<T: Serialize, S: Serializer>(items: &[T], s: S) -> Result<S::Ok, S::Error> {
    match items {
        [only] => only.serialize(s),
        items => items.serialize(s),
    }
}

pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    CompactList::deserialize(d).map(|list| list.0)
}
