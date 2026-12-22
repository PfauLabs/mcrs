use std::collections::BTreeMap;

use mcrs_minecraft_wire::{Encode, VarInt};
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::error::TranslationError;
use crate::remap::{Result, Schema, invalid};

const SOUND_EVENT: &str = "minecraft:sound_event";
const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const EQUIPPABLE: &str = "minecraft:equippable";
const DYED_COLOR: &str = "minecraft:dyed_color";
const SLOTS: [&str; 8] = [
    "mainhand", "feet", "legs", "chest", "head", "offhand", "body", "saddle",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Equippable {
    slot: String,
    #[serde(default = "generic_equip_sound")]
    equip_sound: String,
    asset_id: Option<String>,
    camera_overlay: Option<String>,
    allowed_entities: Option<String>,
    #[serde(default = "enabled")]
    dispensable: bool,
    #[serde(default = "enabled")]
    swappable: bool,
    #[serde(default = "enabled")]
    damage_on_hurt: bool,
    #[serde(default)]
    equip_on_interact: bool,
    #[serde(default, rename = "can_be_sheared")]
    _can_be_sheared: bool,
    #[serde(default, rename = "shearing_sound")]
    _shearing_sound: Option<String>,
}

fn generic_equip_sound() -> String {
    "minecraft:item.armor.equip_generic".to_owned()
}

const fn enabled() -> bool {
    true
}

fn encode(value: &impl Encode, out: &mut Vec<u8>) -> Result<()> {
    value.encode(&mut *out).map_err(invalid)
}

fn optional(value: Option<&str>, out: &mut Vec<u8>) -> Result<()> {
    encode(&value.is_some(), out)?;
    value.map_or(Ok(()), |value| encode(&value, out))
}

pub(crate) fn by_key(value: &RawValue) -> Result<Vec<u8>> {
    let key: String = serde_json::from_str(value.get()).map_err(invalid)?;
    let mut out = Vec::new();
    encode(&false, &mut out)?;
    encode(&key.as_str(), &mut out)?;
    Ok(out)
}

pub(crate) fn wire(older: &Schema, component: &str, value: &RawValue) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match component {
        ATTRIBUTE_MODIFIERS => {
            let modifiers: Vec<BTreeMap<String, Box<RawValue>>> =
                serde_json::from_str(value.get()).map_err(invalid)?;
            if !modifiers.is_empty() {
                return Err(invalid(format!(
                    "{component}: only an empty list has a form"
                )));
            }
            encode(&VarInt(0), &mut out)?;
        }
        DYED_COLOR => {
            let color: i32 = serde_json::from_str(value.get()).map_err(invalid)?;
            encode(&color, &mut out)?;
        }
        EQUIPPABLE => equippable(older, value, &mut out)?,
        _ => {
            return Err(TranslationError::Invalid(format!(
                "{component}: no wire form"
            )));
        }
    }
    Ok(out)
}

fn equippable(older: &Schema, value: &RawValue, out: &mut Vec<u8>) -> Result<()> {
    let value: Equippable = serde_json::from_str(value.get()).map_err(invalid)?;
    let slot = SLOTS
        .iter()
        .position(|slot| *slot == value.slot)
        .and_then(|slot| i32::try_from(slot).ok())
        .ok_or_else(|| invalid(format!("{}: not an equipment slot", value.slot)))?;
    encode(&VarInt(slot), out)?;
    let sound = older.substitute(SOUND_EVENT, &value.equip_sound);
    let id = older
        .domains
        .get(SOUND_EVENT)
        .and_then(|keys| keys.iter().position(|key| key == sound))
        .and_then(|id| i32::try_from(id).ok())
        .and_then(|id| id.checked_add(1))
        .ok_or_else(|| invalid(format!("{sound}: not a sound of {}", older.protocol)))?;
    encode(&VarInt(id), out)?;
    optional(value.asset_id.as_deref(), out)?;
    optional(value.camera_overlay.as_deref(), out)?;
    encode(&value.allowed_entities.is_some(), out)?;
    if let Some(allowed) = &value.allowed_entities {
        let tag = allowed
            .strip_prefix('#')
            .ok_or_else(|| invalid(format!("{allowed}: only a tag has a form")))?;
        encode(&VarInt(0), out)?;
        encode(&tag, out)?;
    }
    for flag in [
        value.dispensable,
        value.swappable,
        value.damage_on_hurt,
        value.equip_on_interact,
    ] {
        encode(&flag, out)?;
    }
    Ok(())
}
