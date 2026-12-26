use alloc::string::ToString;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{NameLookup, NameTable, ShapeError, TextTape, shapes::SHAPES};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt::without_nbt_budget;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_wire::Decode;

use crate::saved_walk::{SavedSink, walk_saved};
use crate::stack_key::TAG_MARKER;

const TAG: u8 = b'#';
const ID: &str = "id";
const COMPONENTS: &str = "components";

pub fn list_tag_members<L: NameLookup>(compound: &mut NbtCompound, names: &L) {
    if names.lists_tags() {
        walk_compound(compound, names);
    }
}

pub fn listed_nbt<L: NameLookup>(mut bytes: &[u8], names: &L) -> Option<NbtTag> {
    if !may_list(bytes, names) {
        return None;
    }
    let mut tag = without_nbt_budget(|| NbtTag::decode(&mut bytes)).ok()?;
    walk_tag(&mut tag, names);
    Some(tag)
}

pub(crate) fn listed_tape<L: NameLookup>(bytes: &[u8], names: &L) -> Option<NbtTag> {
    if !may_list(bytes, names) {
        return None;
    }
    let mut tag = to_nbt_tag(&TextTape::binary(bytes)).ok()?;
    walk_tag(&mut tag, names);
    Some(tag)
}

fn may_list<L: NameLookup>(bytes: &[u8], names: &L) -> bool {
    names.lists_tags() && bytes.contains(&TAG)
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
    let name = ResourceLocation::parse(name)?;
    let component = ComponentType(names.id(NameTable::DataComponentType, name)?);
    let root = SHAPES.component_root(component)?;
    let mut listed = value.clone();
    walk_saved(SHAPES, root, &mut listed, names, &mut Listing(names)).ok()?;
    Some(listed)
}

struct Listing<'a, L>(&'a L);

impl<L: NameLookup> SavedSink for Listing<'_, L> {
    fn tag_set(&mut self, table: NameTable, set: &mut NbtTag) -> Result<(), ShapeError> {
        let members = match set {
            NbtTag::String(text) => text
                .strip_prefix(TAG_MARKER)
                .and_then(ResourceLocation::parse)
                .and_then(|name| self.0.tag_id(table, name))
                .and_then(|id| self.0.tag_members(table, id)),
            _ => None,
        };
        let Some(members) = members else {
            return Ok(());
        };
        let entry = |id: &u16| {
            let name = self.0.name(table, *id).ok_or(ShapeError::Malformed)?;
            Ok(NbtTag::String(name.to_string()))
        };
        *set = match members {
            [only] => entry(only)?,
            members => NbtTag::List(members.iter().map(entry).collect::<Result<_, _>>()?),
        };
        Ok(())
    }

    fn text(&mut self, text: &mut NbtTag) -> Result<(), ShapeError> {
        walk_tag(text, self.0);
        Ok(())
    }
}
