use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::{Decode, VarInt, VarLong};

use mcrs_minecraft_protocol_layout::{LEVEL_PARTICLES_HEAD_774, PARTICLES_774};
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, Remap, TranslateError, mob_effect,
};
use mcrs_minecraft_protocol_translation_rules::command_tree;
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks, award_stats_round_trip};
use mcrs_minecraft_protocol_translation_rules::{map_level_particles, map_particle};

use crate::saved::HOVERS;
use crate::stack;
use crate::state::State;

const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const TEAM_OPTIONS: usize = 1;
const TEAM_RULES: usize = 3;
const TEAM_AFFIXES: usize = 2;
const EXPLOSION_HEAD: usize = 32;
const KNOCKBACK: usize = 24;
const BLOCK_PARTICLE_FACTORS: usize = 8;
const BORDER_HEAD: usize = 32;
const BORDER_SIZES: usize = 16;
const MILLISECONDS_PER_TICK: i64 = 50;
const TICKS_PER_SECOND: i32 = 20;

pub(crate) fn sound(
    c: &mut Ctx<'_, State>,
    target: i32,
    body: &[u8],
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let sounds = &c.hop.down.sound_event;
    let degraded = direct_sound(sounds, body)?;
    c.out
        .edit(&mut session.edits, target, body, |e| map_sound(e, sounds))?;
    session.count_degraded(degraded);
    Ok(Handled::Done)
}

pub(crate) fn explode(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut degraded = 0u64;
    let mut stacks = Stacks::new(
        &c.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    c.out
        .edit(&mut session.edits, target::EXPLODE, frame.body, |e| {
            degraded = explosion(&mut stacks, e)?;
            Ok(())
        })?;
    session.count_degraded(degraded);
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
    let session = &mut *c.session;
    let mut degraded = 0u64;
    c.out.edit(
        &mut session.edits,
        target::SET_PLAYER_TEAM,
        frame.body,
        |e| {
            degraded = team(e)?;
            Ok(())
        },
    )?;
    session.count_degraded(degraded);
    Ok(Handled::Done)
}

pub(crate) fn level_particles(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &c.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    map_level_particles(
        &mut stacks,
        &mut session.edits,
        target::LEVEL_PARTICLES,
        LEVEL_PARTICLES_HEAD_774,
        frame.body,
        &mut c.out,
        |stacks, e| map_particle(stacks, e, &PARTICLES_774, stack::down),
    )
    .map(|()| Handled::Done)
}

pub(crate) fn initialize_border(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut degraded = false;
    c.out.edit(
        &mut session.edits,
        target::INITIALIZE_BORDER,
        frame.body,
        |e| {
            e.bytes(BORDER_HEAD)?;
            lerp_time(e)?;
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            degraded = warning_time(e)?;
            Ok(())
        },
    )?;
    session.count_degraded(u64::from(degraded));
    Ok(Handled::Done)
}

pub(crate) fn border_lerp_size(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.out
        .edit(
            &mut c.session.edits,
            target::SET_BORDER_LERP_SIZE,
            frame.body,
            |e| {
                e.bytes(BORDER_SIZES)?;
                lerp_time(e)
            },
        )
        .map(|()| Handled::Done)
}

pub(crate) fn border_warning_delay(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut degraded = false;
    c.out.edit(
        &mut session.edits,
        target::SET_BORDER_WARNING_DELAY,
        frame.body,
        |e| {
            degraded = warning_time(e)?;
            Ok(())
        },
    )?;
    session.count_degraded(u64::from(degraded));
    Ok(Handled::Done)
}

pub(crate) fn mob_effect_packet(
    c: &mut Ctx<'_, State>,
    target: i32,
    body: &[u8],
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(&mut c.session.edits, target, body, |e| mob_effect(e, down))
        .map(|()| Handled::Done)
}

fn direct_sound(remap: &Remap, body: &[u8]) -> Result<u64, TranslateError> {
    let mut input = body;
    let holder = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let Some(id) = holder.checked_sub(1).and_then(|id| u32::try_from(id).ok()) else {
        return Ok(0);
    };
    Ok(u64::from(remap.get(id).is_none()))
}

fn team(e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    e.read::<&[u8]>()?;
    let method = *e.read::<u8>()?.value();
    if method != TEAM_ADD && method != TEAM_CHANGE {
        return Ok(0);
    }
    let name = e.read::<WireNbt>()?;
    let mut degraded = HOVERS.text(e, &name)?;
    e.bytes(TEAM_OPTIONS)?;
    for _ in 0..TEAM_RULES {
        e.read::<VarInt>()?;
    }
    for _ in 0..TEAM_AFFIXES {
        let affix = e.read::<WireNbt>()?;
        degraded = degraded.saturating_add(HOVERS.text(e, &affix)?);
    }
    Ok(degraded)
}

fn lerp_time(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let time = e.read::<VarLong>()?;
    let milliseconds = time.value().0.saturating_mul(MILLISECONDS_PER_TICK);
    e.replace(&time, &VarLong(milliseconds))
}

fn warning_time(e: &mut Editor<'_, '_>) -> Result<bool, TranslateError> {
    let time = e.read::<VarInt>()?;
    let ticks = time.value().0;
    let seconds = ticks
        .saturating_add(TICKS_PER_SECOND / 2)
        .checked_div_euclid(TICKS_PER_SECOND)
        .ok_or(TranslateError::Internal)?;
    e.replace(&time, &VarInt(seconds))?;
    Ok(ticks.checked_rem_euclid(TICKS_PER_SECOND) != Some(0))
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    e.bytes(EXPLOSION_HEAD)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK)?;
    }
    map_particle(stacks, e, &PARTICLES_774, stack::down)?;
    let degraded = direct_sound(&down.sound_event, e.rest())?;
    map_sound(e, &down.sound_event)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        map_particle(stacks, e, &PARTICLES_774, stack::down)?;
        e.bytes(BLOCK_PARTICLE_FACTORS)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(degraded)
}
