use alloc::string::ToString;
use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Schema, source_only_sound};

use mcrs_minecraft_protocol_translation_rules::{
    KeyWalk, NbtRules, ObjectContent, apply_block_rules, child_mut, direct_sound, substitute_key,
};
use mcrs_minecraft_text::field_name::COMPONENTS;

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const SOUND_EVENT: &str = "sound_event";
const LOCK: &str = "lock";
const ID: &str = "id";

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_6);

static WALK: KeyWalk<()> = KeyWalk::flat(|(), key| substitute_key(&KEY_SUBSTITUTES, key), None);

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_6),
    keys: &KEY_SUBSTITUTES,
    item: None,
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

pub(crate) fn compound_keys(hovers: &NbtRules, compound: &mut NbtCompound) -> u64 {
    apply_block_rules(compound, &BLOCK_RULES);
    let item = compound
        .get(COMPONENTS)
        .and(compound.get_string(ID))
        .map(ToString::to_string)
        .unwrap_or_default();
    let mut dropped = 0u64;
    compound.child_tags.retain_mut(|(name, child)| {
        if name == LOCK {
            let lost = hovers.lock(child);
            dropped = dropped.saturating_add(lost.unwrap_or(1));
            return lost.is_some();
        }
        let lost = match child {
            NbtTag::Compound(components) if name == COMPONENTS => {
                hovers.components(&item, components)
            }
            _ => WALK.child(name, child, &mut |inner| compound_keys(hovers, inner)),
        };
        dropped = dropped.saturating_add(lost);
        true
    });
    dropped
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut |compound| compound_keys(&HOVERS, compound))
}
