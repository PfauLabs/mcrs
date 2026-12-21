use alloc::string::{String, ToString};
use mcrs_minecraft_text::field_name::COMPONENTS;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_773;
use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_rules::{AtlasSubstitute, child_mut, retain_counted};
use mcrs_minecraft_protocol_translation_rules::{
    KeyWalk, ListSounds, SoundIdKey, SoundRule, same_key, source_only, substitute_key,
};

use crate::data::KEY_SUBSTITUTES;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_773;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_773, DATA_COMPONENT_TYPE_774,
};

pub(crate) static ATLASES: [AtlasSubstitute; 1] = [AtlasSubstitute {
    atlas: "minecraft:items",
    substitute: "minecraft:blocks",
}];

pub(crate) static WALK: KeyWalk<()> = KeyWalk::flat(
    |(), key| substitute_key(&KEY_SUBSTITUTES, key),
    SoundRule::of(
        Schema::of(PROTOCOL_1_21_9),
        1,
        ListSounds::PerString,
        SoundIdKey::Skip,
    ),
);

const CONSUMABLE: &str = "minecraft:consumable";
const ANIMATION: &str = "animation";
const SPEAR_ANIMATIONS: [&str; 2] = ["trident", "spear"];
const SPEAR: &str = "spear";
const TRIDENT: &str = "trident";
const REMOVED: char = '!';
const ID: &str = "id";

pub(crate) fn item_components(compound: &mut NbtCompound) -> u64 {
    let Some(NbtTag::Compound(components)) = child_mut(compound, COMPONENTS) else {
        return 0;
    };
    let mut components = core::mem::replace(components, NbtCompound::new());
    let degraded = components_down(compound.get_string(ID).unwrap_or_default(), &mut components);
    if let Some(slot) = child_mut(compound, COMPONENTS) {
        *slot = NbtTag::Compound(components);
    }
    degraded
}

fn counted(item: &str, key: &str) -> bool {
    COMPONENT_DEFAULTS_773.counted(item, key)
}

pub(crate) fn components_down(item: &str, components: &mut NbtCompound) -> u64 {
    let mut degraded = 0u64;
    components.child_tags.retain_mut(|(key, value)| {
        let kept = !source_only_component(key.strip_prefix(REMOVED).unwrap_or(key));
        if !kept && counted(item, key) {
            degraded = degraded.saturating_add(1);
        }
        if kept && same_key(CONSUMABLE, key) {
            animation(value);
        }
        kept
    });
    degraded
}

pub(crate) fn animation(consumable: &mut NbtTag) -> bool {
    rename_animation(consumable, &SPEAR_ANIMATIONS, SPEAR)
}

pub(crate) fn animation_up(consumable: &mut NbtTag) -> bool {
    rename_animation(consumable, &[SPEAR], TRIDENT)
}

fn rename_animation(consumable: &mut NbtTag, names: &[&str], renamed: &str) -> bool {
    let NbtTag::Compound(consumable) = consumable else {
        return false;
    };
    let Some(NbtTag::String(name)) = child_mut(consumable, ANIMATION) else {
        return false;
    };
    let changed = names.contains(&name.as_str()) && name != renamed;
    if changed {
        *name = renamed.to_string();
    }
    changed
}

pub(crate) fn predicates_down(predicates: &mut NbtCompound) -> u64 {
    retain_counted(&mut predicates.child_tags, |(key, _)| {
        let predicate = DATA_COMPONENT_PREDICATE_TYPE_773
            .names()
            .iter()
            .any(|known| same_key(known, key));
        let component = DATA_COMPONENT_TYPE_774
            .names()
            .iter()
            .any(|known| same_key(known, key));
        predicate || !component
    })
}

fn source_only_component(key: &str) -> bool {
    source_only(
        DATA_COMPONENT_TYPE_774.names(),
        DATA_COMPONENT_TYPE_773.names(),
        key,
    )
}

pub(crate) fn substitute_atlas(atlas: &mut String) {
    if let Some(row) = ATLASES.iter().find(|row| same_key(row.atlas, atlas)) {
        *atlas = row.substitute.to_string();
    }
}
