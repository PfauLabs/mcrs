use alloc::string::String;

use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::{Schema, source_only_sound};
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, KeySubstitute, apply_block_rules, direct_sound, full_key,
};
use mcrs_minecraft_text::field_name::{COMPONENTS, ID};

use crate::body::HOVERS;
use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};
use crate::saved::item_down;

pub(crate) const TEXT_FIELDS: [&str; 3] = ["description", "title", "author"];
const CUSTOM_DATA: [&str; 2] = ["custom_data", "minecraft:custom_data"];
const COUNT: &str = "count";
const SOUND_ID: &str = "sound_id";

pub(crate) fn compound(compound: &mut NbtCompound) -> u64 {
    if is_stack(compound) {
        return stack(compound);
    }
    apply_block_rules(compound, &BLOCK_RULES);
    let mut lost = 0u64;
    for (name, child) in &mut compound.child_tags {
        if !CUSTOM_DATA.contains(&name.as_str()) && !TEXT_FIELDS.contains(&name.as_str()) {
            lost = lost.saturating_add(value(name, child));
        }
    }
    lost
}

fn value(name: &str, tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(inner) => compound(inner),
        NbtTag::List(list) => list.iter_mut().fold(0u64, |lost, element| {
            lost.saturating_add(value(name, element))
        }),
        NbtTag::String(key) => {
            if let Some(direct) = key_reference(name, key) {
                *tag = direct;
            }
            0
        }
        _ => 0,
    }
}

fn key_reference(name: &str, key: &mut String) -> Option<NbtTag> {
    let full = full_key(key);
    if let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, &full).first() {
        *key = row.substitute.into();
        return None;
    }
    let direct = name != SOUND_ID
        && Schema::of(PROTOCOL_1_21_4).is_some_and(|older| source_only_sound(older, &full));
    direct.then(|| direct_sound(full))
}

fn is_stack(compound: &NbtCompound) -> bool {
    let counted = matches!(
        compound.get(COUNT),
        Some(NbtTag::Byte(_) | NbtTag::Short(_) | NbtTag::Int(_) | NbtTag::Long(_))
    );
    let items = HOVERS.layouts.and_then(|pair| pair.newer.items);
    counted
        && compound
            .get_string(ID)
            .zip(items)
            .is_some_and(|(id, items)| items.id_of(&full_key(id)).is_some())
}

pub(crate) fn stack(stack: &mut NbtCompound) -> u64 {
    let source = stack.clone();
    match item_down(&HOVERS, stack) {
        HoverItem::Kept(lost) => lost,
        HoverItem::Removed => {
            *stack = source;
            stack.child_tags.retain(|(name, _)| name != COMPONENTS);
            1
        }
    }
}
