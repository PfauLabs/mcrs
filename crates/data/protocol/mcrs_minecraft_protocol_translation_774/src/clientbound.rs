use alloc::string::ToString;
use alloc::vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_layout::{LEVEL_PARTICLES_HEAD_775, PARTICLES_775};
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, Handled, Stacks, add_entity, award_stats_merged, command_tree,
};
use mcrs_minecraft_protocol_translation_rules::{map_level_particles, map_particle};

use crate::body::HOVERS;
use crate::stack;
use crate::state::{ClockState, State};
use mcrs_minecraft_protocol_translation_core::registry_ids::v775::entity_type::FALLING_BLOCK;

const SPECTATOR: u8 = 3;
const CHANGE_GAME_MODE: u8 = 3;
const LOGIN_FLAGS: usize = 3;
const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const TEAM_OPTIONS: usize = 1;
const TEAM_RULES: usize = 3;
const TEAM_AFFIXES: usize = 2;
const EXPLOSION_HEAD: usize = 32;
const KNOCKBACK: usize = 24;
const BLOCK_PARTICLE_FACTORS: usize = 8;

const TEXT: &str = "text";
const TRANSLATE: &str = "translate";
const EXTRA: &str = "extra";
const LOW_DISK_SPACE: &str = "chunk.toast.lowDiskSpace";
const LOW_DISK_SPACE_DESCRIPTION: &str = "chunk.toast.lowDiskSpace.description";
const SEPARATOR: &str = " ";

pub(crate) fn login(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    c.state.spectator = login_game_mode(frame.body)? == SPECTATOR;
    Ok(Handled::Pass)
}

pub(crate) fn respawn(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    c.state.spectator = respawn_game_mode(frame.body)? == SPECTATOR;
    Ok(Handled::Pass)
}

pub(crate) fn game_event(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let event = u8::decode(&mut input).map_err(|_| MALFORMED)?;
    let value = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    if event == CHANGE_GAME_MODE {
        c.state.spectator = value == f32::from(SPECTATOR);
    }
    Ok(Handled::Pass)
}

pub(crate) fn sound(
    c: &mut Ctx<'_, State>,
    target: i32,
    body: &[u8],
) -> Result<Handled, TranslateError> {
    let sounds = &c.hop.down.sound_event;
    c.out
        .edit(&mut c.session.edits, target, body, |e| map_sound(e, sounds))
        .map(|()| Handled::Done)
}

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
        })
        .map(|()| Handled::Done)
}

pub(crate) fn award_stats(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    award_stats_merged(
        &c.hop.down,
        &mut session.edits,
        &mut session.scratch,
        target::AWARD_STATS,
        frame.body,
        &mut c.out,
        Some,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn commands(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    command_tree(c.hop, c.session, target::COMMANDS, frame.body, &mut c.out).map(|()| Handled::Done)
}

pub(crate) fn add_entity_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    add_entity(
        &c.hop.down,
        &mut c.session.edits,
        target::ADD_ENTITY,
        FALLING_BLOCK,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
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
        LEVEL_PARTICLES_HEAD_775,
        frame.body,
        &mut c.out,
        |stacks, e| map_particle(stacks, e, &PARTICLES_775, stack::template_down),
    )
    .map(|()| Handled::Done)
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

fn login_game_mode(body: &[u8]) -> Result<u8, TranslateError> {
    let mut input = body;
    i32::decode(&mut input).map_err(|_| MALFORMED)?;
    bool::decode(&mut input).map_err(|_| MALFORMED)?;
    let dimensions = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    for _ in 0..dimensions {
        <&[u8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    for _ in 0..LOGIN_FLAGS {
        VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    for _ in 0..LOGIN_FLAGS {
        bool::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    respawn_game_mode(input)
}

fn respawn_game_mode(body: &[u8]) -> Result<u8, TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    <&[u8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    i64::decode(&mut input).map_err(|_| MALFORMED)?;
    u8::decode(&mut input).map_err(|_| MALFORMED)
}

pub(crate) fn set_time(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut input = frame.body;
    let game_time = i64::decode(&mut input).map_err(|_| MALFORMED)?;
    let clocks = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let session_clock = session.writer_facts.get().clock;
    let clock = &mut c.state.world_clock;
    for _ in 0..clocks {
        let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let total = VarLong::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let partial = f32::decode(&mut input).map_err(|_| MALFORMED)?;
        let rate = f32::decode(&mut input).map_err(|_| MALFORMED)?;
        if id == session_clock {
            clock.state = Some(ClockState {
                game_time,
                total,
                partial,
                rate,
            });
        }
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let (day_time, advances) = match clock.state {
        Some(state) => (day_time(state, game_time), state.rate > 0.0),
        None => (clock.day_time, false),
    };
    clock.day_time = day_time;
    c.out
        .edit(&mut session.edits, target::SET_TIME, &[], |e| {
            let here = e.here();
            e.insert(&here, &(game_time, day_time, advances))
        })
        .map(|()| Handled::Done)
}

fn day_time(state: ClockState, game_time: i64) -> i64 {
    let elapsed = game_time.wrapping_sub(state.game_time) as f64;
    let exact = state.total as f64 + f64::from(state.partial) + f64::from(state.rate) * elapsed;
    let truncated = exact as i64;
    if (truncated as f64) > exact {
        truncated.saturating_sub(1)
    } else {
        truncated
    }
}

pub(crate) fn low_disk_space(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (session, out) = (&mut *c.session, &mut c.out);
    if !frame.body.is_empty() {
        return Err(MALFORMED);
    }
    let part = |key: &str, value: &str| {
        let mut part = NbtCompound::new();
        part.put_string(key, value.to_string());
        NbtTag::Compound(part)
    };
    let mut content = NbtCompound::new();
    content.put_string(TEXT, alloc::string::String::new());
    content.put_list(
        EXTRA,
        vec![
            part(TRANSLATE, LOW_DISK_SPACE),
            part(TEXT, SEPARATOR),
            part(TRANSLATE, LOW_DISK_SPACE_DESCRIPTION),
        ],
    );
    out.edit(&mut session.edits, target::SYSTEM_CHAT, &[], |e| {
        let here = e.here();
        e.insert(&here, &(NbtTag::Compound(content), false))
    })?;
    session.count_emulation();
    Ok(Handled::Done)
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    e.bytes(EXPLOSION_HEAD)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK)?;
    }
    map_particle(stacks, e, &PARTICLES_775, stack::template_down)?;
    map_sound(e, &down.sound_event)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        map_particle(stacks, e, &PARTICLES_775, stack::template_down)?;
        e.bytes(BLOCK_PARTICLE_FACTORS)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}
