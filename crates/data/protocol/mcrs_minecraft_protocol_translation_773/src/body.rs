use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol::PROTOCOL_1_21_9;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_rules::components_down as rules_components_down;
use mcrs_minecraft_protocol_translation_rules::{
    AtlasSubstitute, Counting, child_mut, retain_counted,
};
use mcrs_minecraft_protocol_translation_rules::{
    KeyWalk, ListSounds, SoundIdKey, SoundRule, same_key, substitute_key,
};

use crate::data::KEY_SUBSTITUTES;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_773;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_774;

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

pub(crate) fn components_down(
    layouts: Option<LayoutPair>,
    item: &str,
    components: &mut NbtCompound,
) -> u64 {
    rules_components_down(
        layouts,
        Counting::Defaults(item),
        components,
        |key, value| {
            if same_key(CONSUMABLE, key) {
                animation(value);
            }
            true
        },
    )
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

pub(crate) fn substitute_atlas(atlas: &mut String) {
    if let Some(row) = ATLASES.iter().find(|row| same_key(row.atlas, atlas)) {
        *atlas = row.substitute.to_string();
    }
}
