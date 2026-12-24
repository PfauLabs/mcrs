use mcrs_minecraft_core::Look;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_protocol_clientbound::{PositionFlag, PositionFlags};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_translation_core::{
    EXPLOSION_CENTER_BYTES, EXPLOSION_SIZE_BYTES, KNOCKBACK_BYTES,
};

use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};

use crate::entity;
use crate::npc::TEAM;
use crate::state::State;

pub(crate) fn player_team(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    if team_name(frame.body)? != TEAM {
        return Ok(Handled::Pass);
    }
    c.session.count_drop();
    Ok(Handled::Done)
}

pub(crate) fn player_position_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let teleport = ClientboundPlayerPosition::decode(&mut &*frame.body).map_err(|_| MALFORMED)?;
    let rotation = &mut c.state.player_rotation;
    *rotation = teleport.flags.resolve_look(*rotation, teleport.look);
    Ok(Handled::Pass)
}

pub(crate) fn player_rotation_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    player_rotation(
        c.session,
        &mut c.state.player_rotation,
        frame.body,
        &mut c.out,
    )?;
    Ok(Handled::Done)
}

pub(crate) fn default_spawn_position(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    c.out
        .edit(target::SET_DEFAULT_SPAWN_POSITION, frame.body, |e| {
            let dimension = e.read::<&str>()?;
            e.remove(&dimension)?;
            e.read::<i64>()?;
            e.read::<f32>()?;
            let pitch = e.read::<f32>()?;
            e.remove(&pitch)
        })?;
    session.count_degraded(1);
    Ok(Handled::Done)
}

pub(crate) fn entity_motion(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.out
        .edit(target::SET_ENTITY_MOTION, frame.body, |e| {
            e.read::<VarInt>()?;
            let motion = e.read::<LpVec3>()?;
            e.replace(&motion, &motion.value().legacy_velocity())?;
            if e.rest().is_empty() {
                Ok(())
            } else {
                Err(MALFORMED)
            }
        })
        .map(|()| Handled::Done)
}

fn team_name(body: &[u8]) -> Result<&str, TranslateError> {
    let mut input = body;
    <&str>::decode(&mut input).map_err(|_| MALFORMED)
}

pub(crate) fn explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(EXPLOSION_CENTER_BYTES)?;
    let size = e.bytes(EXPLOSION_SIZE_BYTES)?;
    e.remove(&size)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK_BYTES)?;
    }
    entity::particle(stacks, e)?;
    map_sound(stacks, &[], e)?;
    let list = e.span(|e| {
        let listed = e.read::<VarInt>()?.value().0;
        let rest = e.rest().len();
        e.bytes(rest)?;
        Ok(listed)
    })?;
    e.remove(&list)?;
    if *list.value() != 0 {
        stacks.count(1);
    }
    Ok(())
}

fn player_rotation(
    session: &mut SessionState,
    rotation: &mut Look,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let yaw = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let yaw_relative = bool::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch_relative = bool::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let relatives: PositionFlags = [
        (yaw_relative, PositionFlag::YRot),
        (pitch_relative, PositionFlag::XRot),
    ]
    .into_iter()
    .filter_map(|(relative, flag)| relative.then_some(flag))
    .collect();
    *rotation = relatives.resolve_look(*rotation, Look { yaw, pitch });
    out.edit(target::PLAYER_ROTATION, &[], |e| {
        let here = e.here();
        e.insert(&here, rotation)
    })?;
    if !relatives.is_empty() {
        session.count_degraded(1);
    }
    Ok(())
}
