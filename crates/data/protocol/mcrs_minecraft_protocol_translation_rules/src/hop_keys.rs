use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;

use crate::key_substitute::{KeySubstitute, direct_sound};

const NAMESPACE: &str = "minecraft:";

pub struct Nested {
    pub degraded: u64,
    pub direct: Option<NbtTag>,
}

impl From<u64> for Nested {
    fn from(degraded: u64) -> Self {
        Self {
            degraded,
            direct: None,
        }
    }
}

impl Nested {
    #[must_use]
    pub fn sound(key: &mut String, degraded: u64) -> Self {
        Self {
            degraded,
            direct: Some(direct_sound(core::mem::take(key))),
        }
    }
}

#[must_use]
pub fn same_key(known: &str, key: &str) -> bool {
    known.strip_prefix(NAMESPACE).unwrap_or(known) == key.strip_prefix(NAMESPACE).unwrap_or(key)
}

pub fn substitute_key(table: &[KeySubstitute], key: &mut String) {
    if let Some(row) = KeySubstitute::rows(table, key).first() {
        *key = row.substitute.to_string();
    }
}

#[must_use]
pub fn source_only_sound(sounds: &[&str], key: &str) -> bool {
    sounds.binary_search(&key).is_ok()
}
