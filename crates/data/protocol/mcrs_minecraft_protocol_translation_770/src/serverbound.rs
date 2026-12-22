use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};

use crate::state::State;

const SNEAK_ACTIONS: i32 = 2;
const LAST_ACTION: i32 = 8;

pub(crate) fn player_command(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let mut sent = true;
    let start = c.out.buf.len();
    c.out.edit(&mut c.session.edits, target, frame.body, |e| {
        e.read::<VarInt>()?;
        let action = e.read::<VarInt>()?;
        e.read::<VarInt>()?;
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
        match action.value().0 {
            0..SNEAK_ACTIONS => sent = false,
            older @ SNEAK_ACTIONS..=LAST_ACTION => {
                e.replace_var_int(&action, older.saturating_sub(SNEAK_ACTIONS))?;
            }
            _ => return Err(MALFORMED),
        }
        Ok(())
    })?;
    if !sent {
        c.out.buf.truncate(start);
    }
    Ok(Handled::Done)
}
