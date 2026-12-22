use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, walk_after_leading_var_int};

use crate::body::HOVERS;
use crate::stack::RULES;
use crate::state::State;

const NO_CHECKSUM: u8 = 0;

pub(crate) fn player_chat(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    walk_after_leading_var_int(c, frame, &HOVERS, &RULES)
}

pub(crate) fn signed_chat(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    c.out.edit(&mut c.session.edits, target, frame.body, |e| {
        let rest = e.rest();
        e.bytes(rest.len())?;
        let end = e.here();
        e.insert(&end, &NO_CHECKSUM)
    })?;
    Ok(Handled::Done)
}
