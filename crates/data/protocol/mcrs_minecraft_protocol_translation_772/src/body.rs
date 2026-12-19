use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_core::{
    Hovers, KeySubstitute, ObjectContent, apply_block_rules, direct_sound, literal_object,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    components: hover_components,
    atlases: &[],
    objects: ObjectContent::Literal,
};

const SOUND_ID: &str = "sound_id";
const NAMESPACE: &str = "minecraft:";
const PROFILE: &str = "minecraft:profile";
const SKIN_PATCH: [&str; 4] = ["texture", "cape", "elytra", "model"];
const SAVED_ENTITY_DATA: [&str; 3] = [
    "minecraft:entity_data",
    "minecraft:block_entity_data",
    "minecraft:bees",
];

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    let mut degraded = u64::from(literal_object(compound));
    apply_block_rules(compound, &BLOCK_RULES);
    for (name, child) in &mut compound.child_tags {
        let nested = match child {
            NbtTag::String(_) if name == SOUND_ID => Nested::from(0),
            NbtTag::String(key) => string(key, child_sound(key)),
            _ => Nested::from(keys(child)),
        };
        if let Some(direct) = nested.direct {
            *child = direct;
        }
        degraded = degraded.saturating_add(nested.degraded);
    }
    degraded
}

struct Nested {
    degraded: u64,
    direct: Option<NbtTag>,
}

impl From<u64> for Nested {
    fn from(degraded: u64) -> Self {
        Self {
            degraded,
            direct: None,
        }
    }
}

fn child_sound(key: &str) -> bool {
    SOURCE_ONLY_SOUNDS.binary_search(&key).is_ok()
}

fn string(key: &mut String, sound: bool) -> Nested {
    if sound {
        return Nested {
            degraded: 0,
            direct: Some(direct_sound(core::mem::take(key))),
        };
    }
    substitute(key);
    Nested::from(0)
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(compound),
        NbtTag::List(list) => list.iter_mut().fold(0u64, |degraded, child| {
            let nested = match child {
                NbtTag::String(key) => {
                    let sound = child_sound(key);
                    string(key, sound)
                }
                _ => Nested::from(keys(child)),
            };
            if let Some(direct) = nested.direct {
                *child = direct;
            }
            degraded.saturating_add(nested.degraded)
        }),
        NbtTag::String(key) => {
            let sound = child_sound(key);
            let nested = string(key, sound);
            if let Some(direct) = nested.direct {
                *tag = direct;
            }
            nested.degraded
        }
        _ => 0,
    }
}

fn hover_components(_item: &str, components: &mut NbtCompound) -> u64 {
    let mut degraded = 0u64;
    for (key, value) in &mut components.child_tags {
        if SAVED_ENTITY_DATA.iter().any(|known| same_key(known, key)) {
            continue;
        }
        if same_key(PROFILE, key) {
            degraded = degraded.saturating_add(skin_patch(value));
        }
        degraded = degraded.saturating_add(keys(value));
    }
    degraded
}

fn skin_patch(profile: &mut NbtTag) -> u64 {
    let NbtTag::Compound(profile) = profile else {
        return 0;
    };
    let listed = profile.child_tags.len();
    profile
        .child_tags
        .retain(|(key, _)| !SKIN_PATCH.contains(&key.as_str()));
    u64::from(profile.child_tags.len() != listed)
}

pub(crate) fn same_key(known: &str, key: &str) -> bool {
    known.strip_prefix(NAMESPACE).unwrap_or(known) == key.strip_prefix(NAMESPACE).unwrap_or(key)
}

fn substitute(key: &mut String) {
    if let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, key).first() {
        *key = row.substitute.to_string();
    }
}
