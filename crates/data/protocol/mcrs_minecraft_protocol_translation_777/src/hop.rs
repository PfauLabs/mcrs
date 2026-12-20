use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_26_3};
use mcrs_minecraft_protocol_translation_core::ids::{v777, v778};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::TextPacket;

use crate::chunk;
use crate::clientbound;
use crate::configuration;
use crate::data::HOP_COMPLETE;
use crate::serverbound;

#[must_use]
pub fn profile() -> Option<&'static EndpointProfile> {
    EndpointProfile::of(PROTOCOL_26_3)
}

#[must_use]
pub fn complete() -> bool {
    HOP_COMPLETE
}

#[must_use]
pub fn session_scope(phase: Phase, id: i32) -> bool {
    phase == Phase::Game && clientbound::is_session(id)
}

pub fn down(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    let Frame { id, body } = frame;
    let written = match phase {
        Phase::Login => login_down(state, id, body, out)?,
        Phase::Configuration => {
            chunk::configure(&mut state.dimensions, id, body)?;
            configuration::down(hop, state, id, body, out)?
        }
        Phase::Game => {
            chunk::down(hop, state, id, body, out)?
                || configuration::play_down(hop, state, id, body, out)?
                || clientbound::down(hop, state, id, body, out)?
        }
    };
    Ok(translated(written))
}

pub fn session_down(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    if !session_scope(phase, frame.id) {
        return down(hop, state, phase, frame, out);
    }
    clientbound::session(hop, state, frame.id, frame.body, out).map(translated)
}

pub fn up(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    serverbound::up(hop, state, phase, frame, out).map(translated)
}

fn translated(written: bool) -> Translated {
    if written {
        Translated::Written
    } else {
        Translated::Unchanged
    }
}

fn login_down(
    state: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id != v778::login_clientbound::LOGIN_DISCONNECT {
        return Ok(false);
    }
    let target = v777::login_clientbound::LOGIN_DISCONNECT;
    let Some(degraded) =
        configuration::HOVERS.rewrite(out, &mut state.edits, target, TextPacket::JsonText, body)?
    else {
        return Ok(false);
    };
    state.count_degraded(degraded);
    Ok(true)
}
