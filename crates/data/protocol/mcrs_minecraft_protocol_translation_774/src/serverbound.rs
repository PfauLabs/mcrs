use glam::DVec3;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_translation_775::container_click;
use mcrs_minecraft_protocol_translation_core::ids::{v774, v775};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, InteractAt, MALFORMED, Phase, Records, SessionState, TranslateError,
};

const INTERACT: i32 = 0;
const ATTACK: i32 = 1;
const INTERACT_AT: i32 = 2;

pub(crate) fn up(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if phase != Phase::Game {
        return Ok(false);
    }
    if frame.id != v774::play_serverbound::INTERACT {
        session.interact_at = None;
    }
    match frame.id {
        v774::play_serverbound::INTERACT => interact(session, frame.body, out).map(|()| true),
        v774::play_serverbound::CONTAINER_CLICK => container_click(
            &hop.up,
            &mut session.edits,
            v775::play_serverbound::CONTAINER_CLICK,
            frame.body,
            out,
        )
        .map(|()| true),
        _ => Ok(false),
    }
}

fn interact(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let action = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let last = session.interact_at.take();
    let (hand, location) = match action {
        ATTACK => {
            bool::decode(&mut input).map_err(|_| MALFORMED)?;
            if !input.is_empty() {
                return Err(MALFORMED);
            }
            let id = if session.spectator {
                v775::play_serverbound::SPECTATE_ENTITY
            } else {
                v775::play_serverbound::ATTACK
            };
            return out.edit(&mut session.edits, id, &[], |e| {
                let here = e.here();
                e.insert(&here, &VarInt(entity))
            });
        }
        INTERACT_AT => {
            let x = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let y = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let z = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let hand = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            session.interact_at = Some(InteractAt { entity, hand });
            (hand, DVec3::new(f64::from(x), f64::from(y), f64::from(z)))
        }
        INTERACT => {
            let hand = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            if last == Some(InteractAt { entity, hand }) {
                bool::decode(&mut input).map_err(|_| MALFORMED)?;
                session.count_drop();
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
        v775::play_serverbound::INTERACT,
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
