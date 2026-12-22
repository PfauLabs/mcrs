use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, Handled, sound_holder_field, sound_key_field,
};

use crate::data::KEY_SUBSTITUTES;
use crate::state::State;

const STOPS_SOURCE: u8 = 1;
const STOPS_SOUND: u8 = 2;

pub(crate) fn sound(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let hop = c.hop;
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            sound_holder_field(hop, &KEY_SUBSTITUTES, e)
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
                e.read::<mcrs_minecraft_protocol::VarInt>()?;
            }
            if flags & STOPS_SOUND != 0 {
                sound_key_field(&KEY_SUBSTITUTES, e)?;
            }
            Ok(())
        })
        .map(Handled::edited)
}
