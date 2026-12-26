use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Schema, source_only_sound};

use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, KeyWalk, NbtRules, ObjectContent, apply_block_rules, child_mut, direct_sound,
    substitute_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const SOUND_EVENT: &str = "sound_event";

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_6);

static WALK: KeyWalk<()> = KeyWalk::flat(|(), key| substitute_key(&KEY_SUBSTITUTES, key), None);

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_6),
    keys: &KEY_SUBSTITUTES,
    item: Some(hover_item),
    conversions: &[],
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
};

pub(crate) fn down(registry: &str, body: &mut NbtTag) -> u64 {
    if registry == JUKEBOX_SONG
        && let NbtTag::Compound(song) = body
        && let Some(sound) = child_mut(song, SOUND_EVENT)
        && matches!(sound, NbtTag::String(key) if OLDER.is_some_and(|older| source_only_sound(older, key)))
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
        .fold(0u64, |dropped, (name, child)| {
            dropped.saturating_add(WALK.child(name, child, &mut compound_keys))
        })
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut compound_keys)
}

fn hover_item(_: &NbtRules, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, components| compound_keys(components))
}
