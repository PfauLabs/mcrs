use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_1_21_7};
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError, drop_unmapped,
};

use crate::data::HOP_COMPLETE;
use crate::{chunk, clientbound, configuration, npc, serverbound, stack};

const SESSION_PACKETS: [i32; 11] = [
    source::ADD_ENTITY,
    source::REMOVE_ENTITIES,
    source::SET_ENTITY_DATA,
    source::SET_EQUIPMENT,
    source::ROTATE_HEAD,
    source::MOVE_ENTITY_POS,
    source::MOVE_ENTITY_POS_ROT,
    source::MOVE_ENTITY_ROT,
    source::ENTITY_POSITION_SYNC,
    source::TELEPORT_ENTITY,
    source::BUNDLE_DELIMITER,
];

#[must_use]
pub fn profile() -> Option<&'static EndpointProfile> {
    EndpointProfile::of(PROTOCOL_1_21_7)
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
    if !session_scope(phase, frame.id) {
        return down(hop, state, phase, frame, out);
    }
    npc::session_down(hop, state, frame, out)?;
    Ok(Translated::Written)
}

pub fn level_end(
    _hop: &HopContext,
    state: &mut SessionState,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    npc::level_end(state, out)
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
