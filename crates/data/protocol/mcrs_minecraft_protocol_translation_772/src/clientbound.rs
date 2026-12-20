use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_layout::{LEVEL_PARTICLES_HEAD_773, PARTICLES_773};

use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::particle_type as newer;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, Frame, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::award_stats_round_trip;
use mcrs_minecraft_protocol_translation_rules::command_tree;
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};
use mcrs_minecraft_protocol_translation_rules::{
    map_level_particles, map_particle_with, particle_options,
};

use crate::entity::velocity;
use crate::npc::TEAM;
use crate::stack;
use crate::state::{PlayerRotation, State};

const EXPLOSION_CENTER: usize = 24;
const EXPLOSION_SIZE: usize = 8;
const KNOCKBACK: usize = 24;
const TELEPORT_MOTION: usize = 48;
const RELATIVE_YAW: i32 = 0x8;
const RELATIVE_PITCH: i32 = 0x10;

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
    level_particles(&mut stacks, &mut session.edits, frame.body, &mut c.out)?;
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
    e.bytes(EXPLOSION_CENTER)?;
    let size = e.bytes(EXPLOSION_SIZE)?;
    e.remove(&size)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK)?;
    }
    particle(stacks, e)?;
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
    let (_, mut input) = input.split_at_checked(TELEPORT_MOTION).ok_or(MALFORMED)?;
    let yaw = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let flags = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    rotation.yaw = turned(rotation.yaw, yaw, flags, RELATIVE_YAW);
    rotation.pitch = turned(rotation.pitch, pitch, flags, RELATIVE_PITCH);
    Ok(())
}

fn turned(kept: f32, value: f32, relatives: i32, flag: i32) -> f32 {
    if relatives & flag != 0 {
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
    let yaw_flag = if yaw_relative { RELATIVE_YAW } else { 0 };
    let pitch_flag = if pitch_relative { RELATIVE_PITCH } else { 0 };
    let relatives = yaw_flag | pitch_flag;
    rotation.yaw = turned(rotation.yaw, yaw, relatives, RELATIVE_YAW);
    rotation.pitch = turned(rotation.pitch, pitch, relatives, RELATIVE_PITCH);
    let written = (rotation.yaw, rotation.pitch);
    out.edit(&mut session.edits, target::PLAYER_ROTATION, &[], |e| {
        let here = e.here();
        e.insert(&here, &written)
    })?;
    if relatives != 0 {
        session.count_degraded(1);
    }
    Ok(())
}

pub(crate) fn level_particles(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    map_level_particles(
        stacks,
        edits,
        target::LEVEL_PARTICLES,
        LEVEL_PARTICLES_HEAD_773,
        body,
        out,
        particle,
    )
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    match id {
        newer::DRAGON_BREATH | newer::FLASH | newer::EFFECT | newer::INSTANT_EFFECT => {
            let options =
                e.span(|e| particle_options(stacks, e, &PARTICLES_773, id, stack::down))?;
            e.remove(&options)?;
            stacks.count(1);
            Ok(())
        }
        _ => particle_options(stacks, e, &PARTICLES_773, id, stack::down),
    }
}
