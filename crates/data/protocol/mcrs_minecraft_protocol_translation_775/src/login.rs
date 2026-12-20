use mcrs_minecraft_protocol_translation_core::ids::{v775, v776};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, Records, SessionState, TranslateError};
use mcrs_minecraft_protocol_translation_rules::TextPacket;

use crate::body::HOVERS;

const SESSION_ID: usize = 16;

pub(crate) fn down(
    state: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == v776::login_clientbound::LOGIN_DISCONNECT {
        let target = v775::login_clientbound::LOGIN_DISCONNECT;
        let Some(degraded) =
            HOVERS.rewrite(out, &mut state.edits, target, TextPacket::JsonText, body)?
        else {
            return Ok(false);
        };
        state.count_degraded(degraded);
        return Ok(true);
    }
    if id != v776::login_clientbound::LOGIN_FINISHED {
        return Ok(false);
    }
    let profile = body
        .len()
        .checked_sub(SESSION_ID)
        .and_then(|end| body.get(..end))
        .ok_or(MALFORMED)?;
    out.copy(v775::login_clientbound::LOGIN_FINISHED, profile)?;
    Ok(true)
}
