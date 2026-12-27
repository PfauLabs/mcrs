use alloc::string::ToString;

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;

use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_rules::{AtlasSubstitute, child_mut};
use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, KeyWalk, ListSounds, SoundIdKey, SoundRule, substitute_key,
};

use crate::data::KEY_SUBSTITUTES;

pub(crate) static ATLASES: [AtlasSubstitute; 1] = [AtlasSubstitute {
    atlas: "minecraft:items",
    substitute: "minecraft:blocks",
}];

pub(crate) static WALK: CompoundWalk<()> = CompoundWalk {
    keys: KeyWalk::flat(
        |(), key| substitute_key(&KEY_SUBSTITUTES, key),
        SoundRule::of(
            Schema::of(PROTOCOL_1_21_9),
            1,
            ListSounds::PerString,
            SoundIdKey::Skip,
        ),
    ),
    field: |_, _, _| None,
};

const ANIMATION: &str = "animation";
const SPEAR_ANIMATIONS: [&str; 2] = ["trident", "spear"];
const SPEAR: &str = "spear";
const TRIDENT: &str = "trident";

pub(crate) fn animation(consumable: &mut NbtTag) {
    rename_animation(consumable, &SPEAR_ANIMATIONS, SPEAR);
}

pub(crate) fn animation_up(consumable: &mut NbtTag) {
    rename_animation(consumable, &[SPEAR], TRIDENT);
}

fn rename_animation(consumable: &mut NbtTag, names: &[&str], renamed: &str) {
    let NbtTag::Compound(consumable) = consumable else {
        return;
    };
    let Some(NbtTag::String(name)) = child_mut(consumable, ANIMATION) else {
        return;
    };
    if names.contains(&name.as_str()) {
        *name = renamed.to_string();
    }
}
