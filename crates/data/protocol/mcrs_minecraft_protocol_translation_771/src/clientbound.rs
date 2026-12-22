use mcrs_minecraft_protocol_translation_core::{EXPLOSION_CENTER_BYTES, KNOCKBACK_BYTES};
use mcrs_minecraft_protocol_translation_core::{Editor, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{OptionsLoss, Stacks, map_particle, map_sound};

use crate::stack;

pub(crate) fn explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(EXPLOSION_CENTER_BYTES)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK_BYTES)?;
    }
    map_particle(stacks, e, stack::down, OptionsLoss::Counted)?;
    map_sound(stacks, e)?;
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}
