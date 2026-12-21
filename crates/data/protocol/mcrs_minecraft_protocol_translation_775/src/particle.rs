use mcrs_minecraft_protocol_translation_core::{Editor, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{OptionsLoss, Stacks, map_particle};

use crate::stack;

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle(stacks, e, stack::down, OptionsLoss::Silent)
}
