use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_26_1};
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError, drop_unmapped,
};

use crate::data::HOP_COMPLETE;
use crate::{chunk, clientbound, configuration, login, serverbound, stack};

#[must_use]
pub fn profile() -> Option<&'static EndpointProfile> {
    EndpointProfile::of(PROTOCOL_26_1)
}

#[must_use]
pub fn complete() -> bool {
    HOP_COMPLETE
}

#[must_use]
pub fn session_scope(phase: Phase, id: i32) -> bool {
    phase == Phase::Game && id == source::ENTITY_EVENT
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
        Phase::Login => login::down(state, id, body, out)?,
        Phase::Configuration => {
            chunk::configure(&mut state.dimensions, id, body)?;
            configuration::down(hop, state, id, body, out)?
        }
        Phase::Game => {
            chunk::down(hop, state, id, body, out)?
                || clientbound::down(hop, state, id, body, out)?
                || configuration::play_down(hop, state, id, body, out)?
                || stack::item_packets(hop, state, id, body, out)?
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
    let Frame { id, body } = frame;
    if serverbound::up(hop, state, phase, frame, out)?
        || (phase == Phase::Game && stack::creative_mode_slot(hop, state, id, body, out)?)
    {
        return Ok(Translated::Written);
    }
    Ok(drop_unmapped(state, hop.plans.up(phase), id))
}
