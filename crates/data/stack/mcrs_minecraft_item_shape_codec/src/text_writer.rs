use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    IdNames, NameIds, NameTable, ShapeError, TextTape, shapes::SHAPES,
};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::without_nbt_budget;
use mcrs_minecraft_nbt_serde::{encode_wire_bytes, from_tag, to_nbt_tag};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::{RawText, Text, TextSerde};
use mcrs_minecraft_wire::{Decode, Encode, Error, Result};

use crate::saved_walk::{SavedSink, TextPlace, walk_saved};
use crate::stack_key::TAG_MARKER;

const TAG: u8 = b'#';
const ID: &str = "id";
const COMPONENTS: &str = "components";
const ACTION: &str = "action";
const CUSTOM: &str = "custom";
const PAYLOAD: &str = "payload";

pub fn list_tag_members<L: NameIds + IdNames>(compound: &mut NbtCompound, names: &L) {
    if names.lists_tags() {
        walk_compound(compound, names);
    }
}

pub fn write_text<'s, I: TextSerde, L: NameIds + IdNames>(
    text: &Text<I>,
    names: &L,
    scratch: &'s mut Vec<u8>,
) -> Result<RawText<'s>> {
    scratch.clear();
    encode_wire_bytes(text, scratch).map_err(Error::other)?;
    if let Some(listed) = listed_nbt(scratch, names) {
        scratch.clear();
        listed.encode(&mut *scratch)?;
    }
    let mut bytes = scratch.as_slice();
    RawText::decode(&mut bytes)
}

fn listed_nbt<L: NameIds + IdNames>(mut bytes: &[u8], names: &L) -> Option<NbtTag> {
    if !may_list(bytes, names) {
        return None;
    }
    let mut tag = without_nbt_budget(|| NbtTag::decode(&mut bytes)).ok()?;
    walk_tag(&mut tag, names).then_some(tag)
}

pub(crate) fn listed_tape<L: NameIds + IdNames>(bytes: &[u8], names: &L) -> Option<Text> {
    if !may_list(bytes, names) {
        return None;
    }
    let mut tag = to_nbt_tag(&TextTape::binary(bytes)).ok()?;
    if !walk_tag(&mut tag, names) {
        return None;
    }
    from_tag(tag).ok()
}

fn may_list<L: IdNames>(bytes: &[u8], names: &L) -> bool {
    names.lists_tags() && bytes.contains(&TAG)
}

fn walk_tag<L: NameIds + IdNames>(tag: &mut NbtTag, names: &L) -> bool {
    match tag {
        NbtTag::Compound(compound) => walk_compound(compound, names),
        NbtTag::List(list) => {
            let mut replaced = false;
            for item in list {
                replaced |= walk_tag(item, names);
            }
            replaced
        }
        _ => false,
    }
}

fn walk_compound<L: NameIds + IdNames>(compound: &mut NbtCompound, names: &L) -> bool {
    let item = matches!(compound.get(ID), Some(NbtTag::String(_)));
    let custom = matches!(compound.get(ACTION), Some(NbtTag::String(action)) if action == CUSTOM);
    let mut replaced = false;
    for (key, child) in &mut compound.child_tags {
        replaced |= match child {
            _ if custom && key.as_str() == PAYLOAD => false,
            NbtTag::Compound(components) if item && key.as_str() == COMPONENTS => {
                list_components(components, names)
            }
            _ => walk_tag(child, names),
        };
    }
    replaced
}

fn list_components<L: NameIds + IdNames>(components: &mut NbtCompound, names: &L) -> bool {
    let mut replaced = false;
    for (name, value) in &mut components.child_tags {
        if holds_tag(value)
            && let Some(listed) = listed_component(name, value, names)
        {
            *value = listed;
            replaced = true;
        }
    }
    replaced
}

fn holds_tag(tag: &NbtTag) -> bool {
    match tag {
        NbtTag::String(text) => text.as_bytes().contains(&TAG),
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(_, tag)| holds_tag(tag)),
        NbtTag::List(list) => list.iter().any(holds_tag),
        _ => false,
    }
}

fn listed_component<L: NameIds + IdNames>(name: &str, value: &NbtTag, names: &L) -> Option<NbtTag> {
    let name = ResourceLocation::parse(name)?;
    let component = ComponentType(names.id(NameTable::DataComponentType, name)?);
    let root = SHAPES.component_root(component)?;
    let mut listed = value.clone();
    let mut listing = Listing {
        names,
        replaced: false,
    };
    walk_saved(SHAPES, root, &mut listed, names, &mut listing).ok()?;
    listing.replaced.then_some(listed)
}

struct Listing<'a, L> {
    names: &'a L,
    replaced: bool,
}

impl<L: NameIds + IdNames> SavedSink for Listing<'_, L> {
    fn entry(&mut self, _: NameTable, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn keeps(&mut self, _: NameTable, _: &NbtTag) -> bool {
        true
    }

    fn stack(&mut self, _: Option<&str>, _: &mut NbtCompound) {}

    fn component_key(&mut self, _: &mut alloc::string::String) {}

    fn predicate(&mut self, _: u16, _: &mut NbtTag) -> bool {
        true
    }

    fn component_predicate(&mut self, _: &str, _: &mut NbtTag) -> bool {
        true
    }

    fn component(&mut self, _: ComponentType, _: &mut NbtTag) -> Result<(), ShapeError> {
        Ok(())
    }

    fn tag_set(&mut self, table: NameTable, set: &mut NbtTag) -> Result<(), ShapeError> {
        let members = match set {
            NbtTag::String(text) => text
                .strip_prefix(TAG_MARKER)
                .and_then(ResourceLocation::parse)
                .and_then(|name| self.names.tag_id(table, name))
                .and_then(|id| self.names.tag_members(table, id)),
            _ => None,
        };
        let Some(members) = members else {
            return Ok(());
        };
        let entry = |id: &u16| {
            let name = self.names.name(table, *id).ok_or(ShapeError::Malformed)?;
            Ok(NbtTag::String(name.to_string()))
        };
        *set = match members {
            [only] => entry(only)?,
            members => NbtTag::List(members.iter().map(entry).collect::<Result<_, _>>()?),
        };
        self.replaced = true;
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag, _: TextPlace) -> Result<(), ShapeError> {
        self.replaced |= walk_tag(text, self.names);
        Ok(())
    }
}
