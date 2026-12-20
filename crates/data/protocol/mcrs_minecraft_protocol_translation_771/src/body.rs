use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_core::source_only_sound;

use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, ObjectContent, any_uuid, apply_block_rules, child_mut, direct_sound,
    substitute_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const SOUND_EVENT: &str = "sound_event";

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
};

pub(crate) fn down(registry: &str, body: &mut NbtTag) -> u64 {
    if registry == JUKEBOX_SONG
        && let NbtTag::Compound(song) = body
        && let Some(sound) = child_mut(song, SOUND_EVENT)
        && matches!(sound, NbtTag::String(key) if source_only_sound(PROTOCOL_1_21_6, key))
        && let NbtTag::String(key) = core::mem::replace(sound, NbtTag::Byte(0))
    {
        *sound = direct_sound(key);
    }
    keys(body)
}

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    compound
        .child_tags
        .iter_mut()
        .fold(0u64, |dropped, (_, child)| {
            dropped.saturating_add(keys(child))
        })
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(compound),
        NbtTag::List(list) => list
            .iter_mut()
            .fold(0u64, |dropped, child| dropped.saturating_add(keys(child))),
        NbtTag::String(key) => {
            substitute_key(&KEY_SUBSTITUTES, key);
            0
        }
        _ => 0,
    }
}

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, components| compound_keys(components))
}
