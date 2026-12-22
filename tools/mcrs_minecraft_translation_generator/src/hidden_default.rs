use serde::Deserialize;
use serde_json::value::RawValue;

use crate::error::TranslationError;
use crate::remap::{Result, invalid};

const ATTRIBUTE_MODIFIERS: &str = "minecraft:attribute_modifiers";
const JUKEBOX_PLAYABLE: &str = "minecraft:jukebox_playable";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Modifiers {
    modifiers: Vec<Modifier>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Modifier {
    #[serde(rename = "type")]
    attribute: String,
    id: String,
    amount: f64,
    operation: String,
    #[serde(default = "any_slot")]
    slot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Jukebox {
    song: String,
}

fn any_slot() -> String {
    "any".to_owned()
}

pub(crate) fn source(component: &str, value: &RawValue) -> Result<Option<String>> {
    match component {
        ATTRIBUTE_MODIFIERS => {
            let value: Modifiers = serde_json::from_str(value.get()).map_err(invalid)?;
            if value.modifiers.is_empty() {
                return Ok(None);
            }
            let rows: Vec<String> = value
                .modifiers
                .iter()
                .map(|modifier| {
                    let Modifier {
                        attribute,
                        id,
                        amount,
                        operation,
                        slot,
                    } = modifier;
                    format!(
                        "Modifier {{ attribute: {attribute:?}, id: {id:?}, amount: {amount:?}, \
                         operation: {operation:?}, slot: {slot:?} }}"
                    )
                })
                .collect();
            Ok(Some(format!(
                "HiddenValue::Modifiers(&[{}])",
                rows.join(", ")
            )))
        }
        JUKEBOX_PLAYABLE => {
            let value: Jukebox = serde_json::from_str(value.get()).map_err(invalid)?;
            Ok(Some(format!("HiddenValue::Song({:?})", value.song)))
        }
        _ => Err(TranslationError::Invalid(format!(
            "{component}: no hidden default"
        ))),
    }
}
