use alloc::string::String;
use mcrs_minecraft_protocol::PROTOCOL_1_21_7;
use mcrs_minecraft_protocol_translation_core::source_only_sound;

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_translation_rules::{Nested, substitute_key};
use mcrs_minecraft_protocol_translation_rules::{apply_block_rules, literal_object};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

const SOUND_ID: &str = "sound_id";

pub(crate) fn compound_keys(compound: &mut NbtCompound) -> u64 {
    let mut degraded = u64::from(literal_object(compound));
    apply_block_rules(compound, &BLOCK_RULES);
    for (name, child) in &mut compound.child_tags {
        let nested = match child {
            NbtTag::String(_) if name == SOUND_ID => Nested::from(0),
            NbtTag::String(key) => string(key, source_only_sound(PROTOCOL_1_21_7, key)),
            _ => Nested::from(keys(child)),
        };
        if let Some(direct) = nested.direct {
            *child = direct;
        }
        degraded = degraded.saturating_add(nested.degraded);
    }
    degraded
}

fn string(key: &mut String, sound: bool) -> Nested {
    if sound {
        return Nested::sound(key, 0);
    }
    substitute_key(&KEY_SUBSTITUTES, key);
    Nested::from(0)
}

pub(crate) fn keys(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => compound_keys(compound),
        NbtTag::List(list) => list.iter_mut().fold(0u64, |degraded, child| {
            let nested = match child {
                NbtTag::String(key) => {
                    let sound = source_only_sound(PROTOCOL_1_21_7, key);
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
            let sound = source_only_sound(PROTOCOL_1_21_7, key);
            let nested = string(key, sound);
            if let Some(direct) = nested.direct {
                *tag = direct;
            }
            nested.degraded
        }
        _ => 0,
    }
}
