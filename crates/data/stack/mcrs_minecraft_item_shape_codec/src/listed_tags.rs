use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{NameLookup, TextTape, shapes::SHAPES};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::ResolveError;
use mcrs_minecraft_text::{DialogRef, ItemHover, Text, TextMap};
use serde::Deserialize;

use crate::saved::Saved;
use crate::saved_seed::SavedSeed;

const TAG: u8 = b'#';
const ID: &str = "id";
const COMPONENTS: &str = "components";

pub fn list_tag_members<L: NameLookup>(compound: &mut NbtCompound, names: &L) {
    if names.lists_tags() {
        walk_compound(compound, names);
    }
}

pub fn listed_text<L: NameLookup>(text: &Text, names: &L) -> Option<Text> {
    if !names.lists_tags() {
        return None;
    }
    text.map(&ListedHovers(names)).ok()
}

pub(crate) fn listed_tape<L: NameLookup>(bytes: &[u8], names: &L) -> Option<Text> {
    if !names.lists_tags() || !bytes.contains(&TAG) {
        return None;
    }
    let text = <Text>::deserialize(TextTape::binary(bytes)).ok()?;
    listed_text(&text, names)
}

fn walk_tag<L: NameLookup>(tag: &mut NbtTag, names: &L) {
    match tag {
        NbtTag::Compound(compound) => walk_compound(compound, names),
        NbtTag::List(list) => {
            for item in list {
                walk_tag(item, names);
            }
        }
        _ => {}
    }
}

fn walk_compound<L: NameLookup>(compound: &mut NbtCompound, names: &L) {
    let item = matches!(compound.get(ID), Some(NbtTag::String(_)));
    for (key, child) in &mut compound.child_tags {
        match child {
            NbtTag::Compound(components) if item && key.as_str() == COMPONENTS => {
                list_components(components, names);
            }
            _ => walk_tag(child, names),
        }
    }
}

fn list_components<L: NameLookup>(components: &mut NbtCompound, names: &L) {
    for (name, value) in &mut components.child_tags {
        if holds_tag(value)
            && let Some(listed) = listed_component(name, value, names)
        {
            *value = listed;
        }
    }
}

fn holds_tag(tag: &NbtTag) -> bool {
    match tag {
        NbtTag::String(text) => text.as_bytes().contains(&TAG),
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(_, tag)| holds_tag(tag)),
        NbtTag::List(list) => list.iter().any(holds_tag),
        _ => false,
    }
}

fn listed_component<L: NameLookup>(name: &str, value: &NbtTag, names: &L) -> Option<NbtTag> {
    let component = ComponentType(DataComponentType::read(name)?.id().number());
    let mut bytes = Vec::new();
    SavedSeed::new(SHAPES, component, names, &mut bytes)?
        .write(value)
        .ok()?;
    let saved = Saved::new(SHAPES, component, &bytes, names)?;
    to_nbt_tag(&saved).ok()
}

struct ListedHovers<'a, L>(&'a L);

impl<L: NameLookup> TextMap<ItemHover, ItemHover> for ListedHovers<'_, L> {
    fn item(&self, item: &ItemHover) -> Result<ItemHover, ResolveError> {
        let mut item = item.clone();
        list_components(&mut item.components, self.0);
        Ok(item)
    }

    fn entity(&self, entity: &ResourceLocationBuf) -> Result<ResourceLocationBuf, ResolveError> {
        Ok(entity.clone())
    }

    fn dialog(&self, dialog: &DialogRef) -> Result<DialogRef, ResolveError> {
        let mut dialog = dialog.clone();
        if let DialogRef::Inline(compound) = &mut dialog {
            walk_compound(compound, self.0);
        }
        Ok(dialog)
    }
}
