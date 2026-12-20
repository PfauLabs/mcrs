use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::{
    AtlasSubstitute, ComponentDefaults, KeySubstitute, child_mut, direct_sound,
};

use crate::data::{HOVER_DEFAULTS, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use mcrs_minecraft_protocol_translation_core::registry_ids::v773 as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v774 as newer;

pub(crate) static ATLASES: [AtlasSubstitute; 1] = [AtlasSubstitute {
    atlas: "minecraft:items",
    substitute: "minecraft:blocks",
}];

const COMPONENTS: &str = "components";
const CONSUMABLE: &str = "minecraft:consumable";
const ANIMATION: &str = "animation";
const SPEAR_ANIMATIONS: [&str; 2] = ["trident", "spear"];
const SPEAR: &str = "spear";
const TRIDENT: &str = "trident";
const REMOVED: char = '!';
const NAMESPACE: &str = "minecraft:";
const ID: &str = "id";

pub(crate) struct Nested {
    pub(crate) degraded: u64,
    pub(crate) direct: Option<NbtTag>,
}

impl From<u64> for Nested {
    fn from(degraded: u64) -> Self {
        Self {
            degraded,
            direct: None,
        }
    }
}

pub(crate) fn child_sound(key: &str) -> bool {
    SOURCE_ONLY_SOUNDS.binary_search(&key).is_ok()
}

pub(crate) fn string(key: &mut String, sound: bool) -> Nested {
    if sound {
        return Nested {
            degraded: 1,
            direct: Some(direct_sound(core::mem::take(key))),
        };
    }
    substitute(key);
    Nested::from(0)
}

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

pub(crate) fn components_down(item: &str, components: &mut NbtCompound) -> u64 {
    let mut degraded = 0u64;
    components.child_tags.retain_mut(|(key, value)| {
        let kept = !source_only_component(key.strip_prefix(REMOVED).unwrap_or(key));
        if !kept && ComponentDefaults::counted(&HOVER_DEFAULTS, item, key) {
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
    let listed = predicates.child_tags.len();
    predicates.child_tags.retain(|(key, _)| {
        let predicate = older::data_component_predicate_type::KEYS
            .iter()
            .any(|known| same_key(known, key));
        let component = newer::data_component_type::KEYS
            .iter()
            .any(|known| same_key(known, key));
        predicate || !component
    });
    u64::try_from(listed.saturating_sub(predicates.child_tags.len())).unwrap_or(u64::MAX)
}

fn source_only_component(key: &str) -> bool {
    let named = |keys: &[&str]| keys.iter().any(|known| same_key(known, key));
    named(&newer::data_component_type::KEYS) && !named(&older::data_component_type::KEYS)
}

pub(crate) fn same_key(known: &str, key: &str) -> bool {
    known.strip_prefix(NAMESPACE).unwrap_or(known) == key.strip_prefix(NAMESPACE).unwrap_or(key)
}

pub(crate) fn substitute_atlas(atlas: &mut String) {
    if let Some(row) = ATLASES.iter().find(|row| same_key(row.atlas, atlas)) {
        *atlas = row.substitute.to_string();
    }
}

fn substitute(key: &mut String) {
    if let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, key).first() {
        *key = row.substitute.to_string();
    }
}
