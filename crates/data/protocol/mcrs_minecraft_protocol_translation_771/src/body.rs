use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema, source_only_sound};

use mcrs_minecraft_protocol_translation_rules::{NbtRules, child_mut, direct_sound};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const SOUND_EVENT: &str = "sound_event";

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_6);

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_6),
    keys: &KEY_SUBSTITUTES,
    blocks: &BLOCK_RULES,
    ..NbtRules::EMPTY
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
    NBT_RULES.body(Direction::Down, body)
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    NBT_RULES.saved_data(Direction::Down, tag)
}
