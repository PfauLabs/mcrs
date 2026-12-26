use alloc::string::ToString;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::never_changes;

use crate::body::{
    Preferred, block_state, keys, newer_forms_up, older_forms_down, sherd_stacks, sherds,
};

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
