use alloc::format;
use alloc::string::{String, ToString};

use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_translation_core::{Schema, source_only_sound};

use crate::text::{KeySubstitute, direct_sound};

const NAMESPACE: &str = "minecraft:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryChange {
    Kept,
    Substituted,
    Direct,
}

#[must_use]
pub fn substitute_entry(
    table: NameTable,
    name: &mut NbtTag,
    keys: &[KeySubstitute],
    older: Option<Schema>,
) -> EntryChange {
    let NbtTag::String(key) = name else {
        return EntryChange::Kept;
    };
    let full = full_key(key);
    if table == NameTable::SoundEvent && older.is_some_and(|older| source_only_sound(older, &full))
    {
        *name = direct_sound(full);
        return EntryChange::Direct;
    }
    let registry = table.registry();
    let row = KeySubstitute::rows(keys, &full)
        .iter()
        .find(|row| registry == row.registry);
    let Some(row) = row else {
        return EntryChange::Kept;
    };
    *key = row.substitute.to_string();
    EntryChange::Substituted
}

#[must_use]
pub fn full_key(key: &str) -> String {
    if key.contains(':') {
        key.to_string()
    } else {
        format!("{NAMESPACE}{key}")
    }
}
