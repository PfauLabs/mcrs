use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_item_component::EntityData;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::ResourceLocation;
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

    fn leaf(&self, leaf: Leaf<'_>) -> NbtTag {
        match leaf {
            Leaf::Int(value) => NbtTag::Int(value),
            Leaf::Boolean(value) => NbtTag::Byte(i8::from(value)),
            Leaf::Name(name) => NbtTag::String(name.to_string()),
        }
    }

    fn profile(&mut self, profile: &Profile) -> Option<NbtTag> {
        to_nbt_tag(profile).ok()
    }

    fn compound(&mut self, compound: &NbtCompound) -> Option<NbtTag> {
        Some(NbtTag::Compound(compound.clone()))
    }

    fn shaped<T: Serialize>(&mut self, value: &T) -> Option<NbtTag> {
        to_nbt_tag(value).ok()
    }

    fn tag(&mut self, tag: &NbtTag) -> Option<NbtTag> {
        Some(tag.clone())
    }

    fn entity_data(
        &mut self,
        data: &NbtCompound,
        entity_type: ResourceLocation<'_>,
    ) -> Option<NbtTag> {
        let mut compound = data.clone();
        compound.put(
            EntityData::TYPE_KEY,
            NbtTag::String(entity_type.to_string()),
        );
        Some(NbtTag::Compound(compound))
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

    fn list<T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut element: impl FnMut(&mut Self, T) -> Result<NbtTag, Fault>,
    ) -> Result<NbtTag, Fault> {
        let items = items.into_iter();
        let mut list: Vec<NbtTag> = Vec::with_capacity(items.size_hint().0);
        for item in items {
            list.push(element(self, item)?);
        }
        Ok(NbtTag::List(list))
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
