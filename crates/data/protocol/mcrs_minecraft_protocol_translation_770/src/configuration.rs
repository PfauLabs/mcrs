use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    AddedTag, Ctx, Handled, RegistryEntry, no_before, registry_data,
};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use crate::body;
use crate::state::State;

const DIALOG: &str = "minecraft:dialog";
const BLOCK: &str = "minecraft:block";
const PLAYS_AMBIENT_DESERT: ResourceLocation<'static> =
    rl!("minecraft:plays_ambient_desert_block_sounds");

pub(crate) const ADDED_TAGS: [AddedTag; 1] = [AddedTag {
    registry: BLOCK,
    name: PLAYS_AMBIENT_DESERT,
    sources: &["minecraft:triggers_ambient_desert_dry_vegetation_block_sounds"],
}];

pub(crate) fn registry(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    if <&str>::decode(&mut input).map_err(|_| MALFORMED)? == DIALOG {
        c.session.count_pruned(1);
        return Ok(Handled::Done);
    }
    registry_data(c, frame, no_before, entry)
}

fn entry(c: &mut Ctx<'_, State>, entry: RegistryEntry<'_>) -> Result<(), TranslateError> {
    let lost = body::registry(entry.registry, entry.tag);
    c.session.count_degraded(lost);
    Ok(())
}
