use mcrs_minecraft_resource::rl;

use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_rules::{AddedTag, Ctx, RegistryEntry};

use crate::body;

pub(crate) const ADDED_TAGS: [AddedTag; 1] = [AddedTag {
    registry: "minecraft:block",
    name: rl!("minecraft:concrete_powder"),
    sources: &["minecraft:concrete_powders"],
}];

pub(crate) fn entry(c: &mut Ctx<'_, ()>, entry: RegistryEntry<'_>) -> Result<(), TranslateError> {
    c.session
        .count_degraded(body::down(entry.registry, entry.tag));
    Ok(())
}
