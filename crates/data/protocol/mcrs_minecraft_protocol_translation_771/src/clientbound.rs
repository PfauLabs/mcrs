use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_translation_core::{Editor, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{OptionsLoss, Stacks, map_particle, map_sound};

use crate::stack;

pub(crate) fn explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(head::EXPLOSION_CENTER_BYTES)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(head::KNOCKBACK_BYTES)?;
    }
    map_particle(stacks, e, stack::down, OptionsLoss::Counted)?;
    map_sound(stacks, e)?;
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}
