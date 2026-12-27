use mcrs_minecraft_protocol::PROTOCOL_1_21_6;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{Direction, Schema, source_only_sound};

use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, KeyWalk, NbtRules, ObjectContent, Side, TextForm, child_mut, direct_sound,
    substitute_key,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const JUKEBOX_SONG: &str = "minecraft:jukebox_song";
const SOUND_EVENT: &str = "sound_event";

const OLDER: Option<Schema> = Schema::of(PROTOCOL_1_21_6);

static WALK: CompoundWalk<()> = CompoundWalk {
    keys: KeyWalk::flat(|(), key| substitute_key(&KEY_SUBSTITUTES, key), None),
    reshape: |_, _| {},
    field: |_, _, _| None,
    predicates: |_, _| 0,
};

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_1_21_6),
    down_source: Side::Older,
    keys: &KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &[],
    fields: &[],
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &BLOCK_RULES,
    renames: &[],
    key_renames: &[],
    reads: |_, _| false,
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

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(&HOVERS, Direction::Down, tag, ())
}
