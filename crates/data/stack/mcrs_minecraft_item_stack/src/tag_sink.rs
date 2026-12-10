use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use serde::Serialize;

use crate::fault::Fault;
use crate::saved_key::REMOVAL_MARKER;
use crate::saved_sink::Field;
use crate::saved_sink::KeyedEntry;
use crate::saved_sink::Leaf;
use crate::saved_sink::MapKey;
use crate::saved_sink::SavedSink;
use crate::saved_sink::WireOnly;

pub(crate) struct TagSink;

impl SavedSink for TagSink {
    type Node = NbtTag;

    const WIRE_ONLY: WireOnly = WireOnly::Refuse;

    fn leaf(&self, leaf: Leaf) -> NbtTag {
        match leaf {
            Leaf::Int(value) => NbtTag::Int(value),
        }
    }

    fn shaped<T: Serialize>(&mut self, value: &T) -> Option<NbtTag> {
        to_nbt_tag(value).ok()
    }

    fn tag(&mut self, tag: &NbtTag) -> Option<NbtTag> {
        Some(tag.clone())
    }

    fn fields(&self, fields: impl IntoIterator<Item = Field<NbtTag>>) -> NbtTag {
        let mut map = NbtCompound::new();
        for field in fields {
            if let Some(value) = field.value {
                map.put(field.key, value);
            }
        }
        NbtTag::Compound(map)
    }

    fn keyed_map<'a, T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut entry: impl FnMut(&mut Self, T) -> Result<KeyedEntry<'a, NbtTag>, Fault>,
    ) -> Result<NbtTag, Fault> {
        let items = items.into_iter();
        let mut child_tags: Vec<(String, NbtTag)> = Vec::with_capacity(items.size_hint().0);
        for item in items {
            entry(self, item).map(|entry| push_keyed(&mut child_tags, entry))?;
        }
        Ok(NbtTag::Compound(NbtCompound { child_tags }))
    }
}

#[inline(never)]
fn push_keyed(child_tags: &mut Vec<(String, NbtTag)>, entry: KeyedEntry<'_, NbtTag>) {
    let KeyedEntry { key, value } = entry;
    let key = match key {
        MapKey::Name(name) => name.to_string(),
        MapKey::Removal(name) => format!("{REMOVAL_MARKER}{name}"),
    };
    child_tags.push((key, value));
}
