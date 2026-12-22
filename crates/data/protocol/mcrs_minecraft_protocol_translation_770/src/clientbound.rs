use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx, Handled};

use crate::data::KEY_SUBSTITUTES;
use crate::state::State;

const UI_SOURCE: i32 = 10;
const MASTER_SOURCE: i32 = 0;

fn source(source: i32) -> i32 {
    if source == UI_SOURCE {
        MASTER_SOURCE
    } else {
        source
    }
}

pub(crate) fn sound(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    rules::sound(c, frame, &KEY_SUBSTITUTES, source)
}

pub(crate) fn stop_sound(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    rules::stop_sound(c, frame, &KEY_SUBSTITUTES, source)
}
