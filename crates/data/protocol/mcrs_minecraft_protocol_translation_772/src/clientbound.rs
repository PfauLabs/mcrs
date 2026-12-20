use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_clientbound::{PositionFlag, PositionFlags};
use mcrs_minecraft_protocol_field::LpVec3;

use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::award_stats_round_trip;
use mcrs_minecraft_protocol_translation_rules::command_tree;
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};

use crate::entity::{self, velocity};
use crate::npc::TEAM;
use crate::state::{PlayerRotation, State};

pub(crate) fn explode(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &c.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    c.out
        .edit(&mut session.edits, target::EXPLODE, frame.body, |e| {
            explosion(&mut stacks, e)
        })?;
    Ok(Handled::Done)
}

pub(crate) fn award_stats(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    award_stats_round_trip(
        c.hop,
        c.session,
        target::AWARD_STATS,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn commands(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    command_tree(c.hop, c.session, target::COMMANDS, frame.body, &mut c.out).map(|()| Handled::Done)
}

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

pub(crate) fn level_particles_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &c.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    entity::level_particles(&mut stacks, &mut session.edits, frame.body, &mut c.out)?;
    Ok(Handled::Done)
}

pub(crate) fn player_position_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    player_position(&mut c.state.player_rotation, frame.body)?;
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
    c.out.edit(
        &mut session.edits,
        target::SET_DEFAULT_SPAWN_POSITION,
        frame.body,
        |e| {
            let dimension = e.read::<&str>()?;
            e.remove(&dimension)?;
            e.read::<i64>()?;
            e.read::<f32>()?;
            let pitch = e.read::<f32>()?;
            e.remove(&pitch)
        },
    )?;
    session.count_degraded(1);
    Ok(Handled::Done)
}

pub(crate) fn entity_motion(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.out
        .edit(
            &mut c.session.edits,
            target::SET_ENTITY_MOTION,
            frame.body,
            |e| {
                e.read::<VarInt>()?;
                let motion = e.read::<LpVec3>()?;
                e.replace(&motion, &velocity(*motion.value()))?;
                if e.rest().is_empty() {
                    Ok(())
                } else {
                    Err(MALFORMED)
                }
            },
        )
        .map(|()| Handled::Done)
}

fn team_name(body: &[u8]) -> Result<&str, TranslateError> {
    let mut input = body;
    <&str>::decode(&mut input).map_err(|_| MALFORMED)
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    e.bytes(head::EXPLOSION_CENTER_BYTES)?;
    let size = e.bytes(head::EXPLOSION_SIZE_BYTES)?;
    e.remove(&size)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(head::KNOCKBACK_BYTES)?;
    }
    entity::particle(stacks, e)?;
    map_sound(e, &down.sound_event)?;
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

fn player_position(rotation: &mut PlayerRotation, body: &[u8]) -> Result<(), TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    let (_, mut input) = input
        .split_at_checked(head::TELEPORT_MOTION_BYTES)
        .ok_or(MALFORMED)?;
    let yaw = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let flags = PositionFlags::decode(&mut input).map_err(|_| MALFORMED)?;
    rotation.yaw = turned(rotation.yaw, yaw, flags, PositionFlag::YRot);
    rotation.pitch = turned(rotation.pitch, pitch, flags, PositionFlag::XRot);
    Ok(())
}

fn turned(kept: f32, value: f32, relatives: PositionFlags, flag: PositionFlag) -> f32 {
    if relatives.contains(flag) {
        kept + value
    } else {
        value
    }
}

fn player_rotation(
    session: &mut SessionState,
    rotation: &mut PlayerRotation,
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
    rotation.yaw = turned(rotation.yaw, yaw, relatives, PositionFlag::YRot);
    rotation.pitch = turned(rotation.pitch, pitch, relatives, PositionFlag::XRot);
    let written = (rotation.yaw, rotation.pitch);
    out.edit(&mut session.edits, target::PLAYER_ROTATION, &[], |e| {
        let here = e.here();
        e.insert(&here, &written)
    })?;
    if !relatives.is_empty() {
        session.count_degraded(1);
    }
    Ok(())
}
