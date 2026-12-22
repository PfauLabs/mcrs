use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, Handled, sound_holder_field, sound_key_field,
};

use crate::data::KEY_SUBSTITUTES;
use crate::state::State;

const UI_SOURCE: i32 = 10;
const MASTER_SOURCE: i32 = 0;
const STOPS_SOURCE: u8 = 1;
const STOPS_SOUND: u8 = 2;

fn source(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    if field.value().0 == UI_SOURCE {
        e.replace_var_int(&field, MASTER_SOURCE)?;
    }
    Ok(())
}

pub(crate) fn sound(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let hop = c.hop;
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            sound_holder_field(hop, &KEY_SUBSTITUTES, e)?;
            source(e)
        })
        .map(Handled::edited)
}

pub(crate) fn stop_sound(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            let flags = *e.read::<u8>()?.value();
            if flags & STOPS_SOURCE != 0 {
                source(e)?;
            }
            if flags & STOPS_SOUND != 0 {
                sound_key_field(&KEY_SUBSTITUTES, e)?;
            }
            Ok(())
        })
        .map(Handled::edited)
}
