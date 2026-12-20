use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::{Ctx, RegistryEntry};

use crate::body;

pub(crate) fn entry(c: &mut Ctx<'_, ()>, entry: RegistryEntry<'_>) -> Result<(), TranslateError> {
    c.session
        .count_degraded(body::down(entry.registry, entry.tag));
    Ok(())
}
