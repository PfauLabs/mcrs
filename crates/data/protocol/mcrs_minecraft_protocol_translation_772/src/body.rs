use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol_translation_core::Schema;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::{
    KeyWalk, ListSounds, SoundIdKey, SoundRule, substitute_key,
};
use mcrs_minecraft_protocol_translation_rules::{apply_block_rules, literal_object};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

static WALK: KeyWalk<()> = KeyWalk::flat(
    |(), key| substitute_key(&KEY_SUBSTITUTES, key),
    SoundRule::of(
        Schema::of(PROTOCOL_1_21_7),
        0,
        ListSounds::PerString,
        SoundIdKey::Skip,
    ),
);

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    let mut degraded = u64::from(literal_object(compound));
    apply_block_rules(compound, &BLOCK_RULES);
    for (name, child) in &mut compound.child_tags {
        degraded = degraded.saturating_add(WALK.child(name, child, &mut compound_keys));
    }
    degraded
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    WALK.tag(tag, (), &mut compound_keys)
}
