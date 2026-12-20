use crate::data::HOP_COMPLETE;
use crate::serverbound;
use crate::{body, chunk, clientbound, configuration};
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_26_2};
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError, drop_unmapped,
};
use mcrs_minecraft_protocol_translation_rules::TextPacket;

#[must_use]
pub fn profile() -> Option<&'static EndpointProfile> {
    EndpointProfile::of(PROTOCOL_26_2)
}

#[must_use]
pub fn complete() -> bool {
    HOP_COMPLETE
}

#[must_use]
pub fn session_scope(phase: Phase, id: i32) -> bool {
    phase == Phase::Game
        && matches!(
            id,
            source::CONTAINER_SET_CONTENT | source::CONTAINER_SET_SLOT
        )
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
        Phase::Configuration => configuration::down(hop, state, id, body, out)?,
        Phase::Game => {
            chunk::down(hop, state, id, body, out)?
                || clientbound::down(hop, state, id, body, out)?
                || configuration::play_down(hop, state, id, body, out)?
        }
    };
    if written {
        return Ok(Translated::Written);
    }
    Ok(drop_unmapped(state, hop.plans.down(phase), id))
}

pub fn session_down(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    down(hop, state, phase, frame, out)
}

pub fn up(
    hop: &HopContext,
    state: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    let id = frame.id;
    if serverbound::up(hop, state, phase, frame, out)? {
        return Ok(Translated::Written);
    }
    Ok(drop_unmapped(state, hop.plans.up(phase), id))
}

fn login_down(
    state: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id != v777::login_clientbound::LOGIN_DISCONNECT {
        return Ok(false);
    }
    let target = v776::login_clientbound::LOGIN_DISCONNECT;
    let Some(degraded) =
        body::HOVERS.rewrite(out, &mut state.edits, target, TextPacket::JsonText, body)?
    else {
        return Ok(false);
    };
    state.count_degraded(degraded);
    Ok(true)
}
