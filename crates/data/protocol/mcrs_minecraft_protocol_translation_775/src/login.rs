use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};

const SESSION_ID: usize = 16;

pub(crate) fn finished(c: &mut Ctx<'_, ()>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let profile = frame
        .body
        .len()
        .checked_sub(SESSION_ID)
        .and_then(|end| frame.body.get(..end))
        .ok_or(MALFORMED)?;
    c.out
        .copy(clientbound_v775::login_clientbound::LOGIN_FINISHED, profile)?;
    Ok(Handled::Done)
}
