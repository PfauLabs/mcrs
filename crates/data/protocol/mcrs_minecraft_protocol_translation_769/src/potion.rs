use alloc::string::{String, ToString};

use mcrs_minecraft_protocol_translation_core::{Remaps, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{KeySubstitute, full_key};

use crate::data::KEY_RENAMES;

fn renamed(key: &str) -> Option<&'static str> {
    KeySubstitute::rows(&KEY_RENAMES, &full_key(key))
        .first()
        .map(|row| row.substitute)
}

pub(crate) fn entity_type_up(key: &mut String) {
    if let Some(newer) = renamed(key) {
        *key = newer.to_string();
    }
}

pub(crate) fn entity_type_id_up(remaps: &Remaps, id: u32) -> Result<i32, TranslateError> {
    let newer = remaps
        .from
        .entity_types
        .and_then(|order| order.name(id))
        .and_then(renamed)
        .and_then(|key| remaps.to.entity_types?.id_of(key));
    match newer {
        Some(id) => i32::try_from(id).map_err(|_| TranslateError::Internal),
        None => remaps.entity_type.wire(id),
    }
}
