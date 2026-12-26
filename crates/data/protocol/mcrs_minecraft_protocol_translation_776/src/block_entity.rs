use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::never_changes;
use mcrs_minecraft_text::field_name::COMPONENTS;

use crate::body::{Preferred, block_state, keys, newer_forms_up, older_forms_down};

pub(crate) const SHERD_SIDES: [&str; 4] = ["back", "left", "right", "front"];

const BRICK: &str = "minecraft:brick";
const SHERDS: &str = "sherds";
const STATE_FIELDS: [&str; 6] = [
    "BlockState",
    "block_state",
    "carriedBlockState",
    "inBlockState",
    "DisplayState",
    "blockState",
];

#[derive(Clone, Copy)]
enum Way {
    Down,
    Up,
}

pub(crate) fn down(root: &mut NbtCompound) -> u64 {
    walk_compound(root, Way::Down);
    let mut tag = NbtTag::Compound(core::mem::replace(root, NbtCompound::new()));
    let forms = older_forms_down(&mut tag).dropped;
    let dropped = keys(&mut tag, Preferred::Item).saturating_add(forms);
    if let NbtTag::Compound(compound) = tag {
        *root = compound;
    }
    dropped
}

pub(crate) fn up(root: &mut NbtCompound) {
    walk_compound(root, Way::Up);
    let mut tag = NbtTag::Compound(core::mem::replace(root, NbtCompound::new()));
    newer_forms_up(&mut tag);
    if let NbtTag::Compound(compound) = tag {
        *root = compound;
    }
}

fn walk(tag: &mut NbtTag, way: Way) {
    match tag {
        NbtTag::Compound(compound) => walk_compound(compound, way),
        NbtTag::List(list) => list.iter_mut().for_each(|child| walk(child, way)),
        _ => {}
    }
}

fn walk_compound(compound: &mut NbtCompound, way: Way) {
    for (name, child) in &mut compound.child_tags {
        if never_changes(name) {
            continue;
        }
        if name == SHERDS {
            match way {
                Way::Down => {
                    sherds(child);
                }
                Way::Up => sherd_stacks(child),
            }
        } else if STATE_FIELDS.contains(&name.as_str()) {
            match way {
                Way::Down => state(child),
                Way::Up => state_up(child),
            }
        } else {
            walk(child, way);
        }
    }
}

pub(crate) fn sherd_stacks(tag: &mut NbtTag) {
    let NbtTag::List(items) = tag else {
        return;
    };
    let mut stacks = NbtCompound::new();
    for (index, side) in SHERD_SIDES.iter().enumerate() {
        let id = match items.get(index) {
            Some(NbtTag::String(id)) => id.clone(),
            _ => BRICK.to_string(),
        };
        let mut stack = NbtCompound::new();
        stack.put_string("id", id);
        stacks.put_component(side, stack);
    }
    *tag = NbtTag::Compound(stacks);
}

fn state_up(tag: &mut NbtTag) {
    let NbtTag::Compound(compound) = tag else {
        return;
    };
    for (name, _) in &mut compound.child_tags {
        match name.as_str() {
            "Name" => *name = "id".to_string(),
            "Properties" => *name = "properties".to_string(),
            _ => {}
        }
    }
}

pub(crate) fn sherds(tag: &mut NbtTag) -> u64 {
    let NbtTag::Compound(stacks) = tag else {
        return 0;
    };
    let lost = SHERD_SIDES
        .iter()
        .filter(|side| matches!(stacks.get(side), Some(NbtTag::Compound(stack)) if !is_one_plain_item(stack)))
        .count();
    let items: Vec<NbtTag> = SHERD_SIDES
        .iter()
        .map(|side| match stacks.get(side) {
            Some(NbtTag::Compound(stack)) => match stack.get("id") {
                Some(NbtTag::String(id)) => NbtTag::String(id.clone()),
                _ => NbtTag::String(BRICK.to_string()),
            },
            _ => NbtTag::String(BRICK.to_string()),
        })
        .collect();
    *tag = NbtTag::List(items);
    u64::try_from(lost).unwrap_or(u64::MAX)
}

fn is_one_plain_item(stack: &NbtCompound) -> bool {
    matches!(stack.get("count"), None | Some(NbtTag::Int(1)))
        && !matches!(stack.get(COMPONENTS), Some(NbtTag::Compound(components)) if !components.is_empty())
}

fn state(tag: &mut NbtTag) {
    match tag {
        NbtTag::String(name) => {
            let mut state = NbtCompound::new();
            state.put_string("Name", core::mem::take(name));
            *tag = NbtTag::Compound(state);
        }
        NbtTag::Compound(compound) => {
            *compound = block_state(core::mem::replace(compound, NbtCompound::new()));
        }
        _ => {}
    }
}
