use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_1_21_9};
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError, drop_unmapped,
};

use crate::data::HOP_COMPLETE;
use crate::{chunk, clientbound, configuration, entity, screen, stack};

const SESSION_PACKETS: [i32; 10] = [
    source::ADD_ENTITY,
    source::REMOVE_ENTITIES,
    source::SET_ENTITY_DATA,
    source::OPEN_SCREEN,
    source::MOUNT_SCREEN_OPEN,
    source::CONTAINER_CLOSE,
    source::CONTAINER_SET_CONTENT,
    source::CONTAINER_SET_DATA,
    source::CONTAINER_SET_SLOT,
    source::SET_TIME,
];

#[must_use]
pub fn profile() -> Option<&'static EndpointProfile> {
    EndpointProfile::of(PROTOCOL_1_21_9)
}

#[must_use]
pub fn complete() -> bool {
    HOP_COMPLETE
}

#[must_use]
pub fn session_scope(phase: Phase, id: i32) -> bool {
    phase == Phase::Game && SESSION_PACKETS.contains(&id)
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
        Phase::Login => false,
        Phase::Configuration => configuration::down(hop, state, id, body, out)?,
        Phase::Game => {
            screen::down(hop, state, id, body, out)?
                || chunk::down(hop, state, id, body, out)?
                || entity::down(hop, state, id, body, out)?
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
    if phase == Phase::Game
        && (stack::container_click(hop, state, id, body, out)?
            || stack::creative_mode_slot(hop, state, id, body, out)?)
    {
        return Ok(Translated::Written);
    }
    Ok(drop_unmapped(state, hop.plans.up(phase), id))
}
