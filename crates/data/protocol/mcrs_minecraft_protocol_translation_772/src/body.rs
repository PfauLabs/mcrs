use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_core::{
    Hovers, KeySubstitute, ObjectContent, apply_block_rules, direct_sound, literal_object,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES, SOURCE_ONLY_SOUNDS};
use crate::saved;

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &KEY_SUBSTITUTES,
    item: saved::hover_item,
    atlases: &[],
    objects: ObjectContent::Literal,
};

const SOUND_ID: &str = "sound_id";
const NAMESPACE: &str = "minecraft:";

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

pub(crate) fn same_key(known: &str, key: &str) -> bool {
    known.strip_prefix(NAMESPACE).unwrap_or(known) == key.strip_prefix(NAMESPACE).unwrap_or(key)
}

fn substitute(key: &mut String) {
    if let Some(row) = KeySubstitute::rows(&KEY_SUBSTITUTES, key).first() {
        *key = row.substitute.to_string();
    }
}
