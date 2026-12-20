use glam::DVec3;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_serverbound::action_id::{ATTACK_774, INTERACT_774, INTERACT_AT_774};
use mcrs_minecraft_protocol_serverbound::packet_ids::v774 as serverbound_v774;
use mcrs_minecraft_protocol_serverbound::packet_ids::v775 as serverbound_v775;
use mcrs_minecraft_protocol_translation_core::{
    Frame, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, container_click};

use crate::state::{InteractAt, State};

pub(crate) fn clear_interact_at(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    if frame.id != serverbound_v774::play_serverbound::INTERACT {
        c.state.interact_at = None;
    }
    Ok(Handled::Pass)
}

pub(crate) fn container_click_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click(
        &c.hop.up,
        &mut c.session.edits,
        serverbound_v775::play_serverbound::CONTAINER_CLICK,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn interact_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    interact(c.session, c.state, frame.body, &mut c.out).map(|()| Handled::Done)
}

fn interact(
    session: &mut SessionState,
    state: &mut State,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let action = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let last = state.interact_at.take();
    let (hand, location) = match action {
        ATTACK_774 => {
            bool::decode(&mut input).map_err(|_| MALFORMED)?;
            if !input.is_empty() {
                return Err(MALFORMED);
            }
            let id = if state.spectator {
                serverbound_v775::play_serverbound::SPECTATE_ENTITY
            } else {
                serverbound_v775::play_serverbound::ATTACK
            };
            return out.edit(&mut session.edits, id, &[], |e| {
                let here = e.here();
                e.insert(&here, &VarInt(entity))
            });
        }
        INTERACT_AT_774 => {
            let x = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let y = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let z = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let hand = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            state.interact_at = Some(InteractAt { entity, hand });
            (hand, DVec3::new(f64::from(x), f64::from(y), f64::from(z)))
        }
        INTERACT_774 => {
            let hand = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            if last == Some(InteractAt { entity, hand }) {
                bool::decode(&mut input).map_err(|_| MALFORMED)?;
                return Ok(());
            }
            (hand, DVec3::ZERO)
        }
        _ => return Err(MALFORMED),
    };
    let sneaking = bool::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.edit(
        &mut session.edits,
        serverbound_v775::play_serverbound::INTERACT,
        &[],
        |e| {
            let here = e.here();
            e.insert(
                &here,
                &(VarInt(entity), VarInt(hand), LpVec3(location), sneaking),
            )
        },
    )
}
