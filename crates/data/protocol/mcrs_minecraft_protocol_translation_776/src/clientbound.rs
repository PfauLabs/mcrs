use mcrs_minecraft_game_mode::OptGameMode;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::level_event;
use mcrs_minecraft_protocol_translation_rules::Handled;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::Frame;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Records, Remaps, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::{award_stats_merged_with, map_sound};

use crate::body::HOVERS;
use crate::chunk::bit_set;
use crate::particle;
use crate::state::State;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_predicate_key::custom_stat_keys::CustomStat;
use mcrs_minecraft_protocol_translation_rules::Stacks;

const CUSTOM_STAT: &str = "minecraft:custom_stat";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";

const ANIMATE_MAIN_HAND: u8 = 0;
const ANIMATE_OFF_HAND: u8 = 3;

const WAX_COUNT: i32 = 4;
const WAX_SPREAD: f32 = 0.35;

struct Animation {
    source: u8,
    target: u8,
}

const ANIMATIONS: [Animation; 3] = [
    Animation {
        source: 0,
        target: 2,
    },
    Animation {
        source: 1,
        target: 4,
    },
    Animation {
        source: 2,
        target: 5,
    },
];

pub(crate) fn login(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    c.out
        .edit(&mut c.session.edits, target::LOGIN, frame.body, |e| {
            login_head(e)?;
            spawn_info(e)
        })
        .map(|()| Handled::Done)
}

pub(crate) fn respawn(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    c.out
        .edit(
            &mut c.session.edits,
            target::RESPAWN,
            frame.body,
            spawn_info,
        )
        .map(|()| Handled::Done)
}

pub(crate) fn explode(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let hop = c.hop;
    let (play_sound, body) = frame.body.split_last().ok_or(MALFORMED)?;
    let session = &mut *c.session;
    let mut stacks = Stacks::new(&hop.down, &[], &mut session.counters.degraded);
    c.out
        .edit(&mut session.edits, target::EXPLODE, body, |e| {
            explosion(hop, &mut stacks, *play_sound, e)
        })
        .map(|()| Handled::Done)
}

fn login_head(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.bytes(5)?;
    let dimensions = e.read::<VarInt>()?.value().0;
    for _ in 0..dimensions {
        e.read::<&[u8]>()?;
    }
    for _ in 0..3 {
        e.read::<VarInt>()?;
    }
    e.bytes(3).map(drop)
}

fn spawn_info(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    e.read::<&[u8]>()?;
    e.bytes(size_of::<i64>())?;
    let modes = e.span(|e| {
        let game_mode = u8::try_from(e.read::<VarInt>()?.value().0).map_err(|_| MALFORMED)?;
        let previous = match e.read::<VarInt>()?.value().0 {
            0 => OptGameMode::LEGACY_NONE_BYTE,
            stored => u8::try_from(stored - 1).map_err(|_| MALFORMED)?,
        };
        Ok([game_mode, previous])
    })?;
    let value = *modes.value();
    e.replace(&modes, &value)
}

pub(crate) fn swing(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let action = match VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0 {
        0 => ANIMATE_MAIN_HAND,
        1 => ANIMATE_OFF_HAND,
        _ => {
            session.count_drop();
            return Ok(Handled::Done);
        }
    };
    animation(out, &mut session.edits, entity, action).map(|()| Handled::Done)
}

pub(crate) fn animate(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let action = u8::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let Some(row) = ANIMATIONS.iter().find(|row| row.source == action) else {
        session.count_drop();
        return Ok(Handled::Done);
    };
    animation(out, &mut session.edits, entity, row.target).map(|()| Handled::Done)
}

fn animation(
    out: &mut Records<'_>,
    edits: &mut Edits,
    entity: i32,
    action: u8,
) -> Result<(), TranslateError> {
    out.edit(edits, target::ANIMATE, &[], |e| {
        let here = e.here();
        e.insert(&here, &(VarInt(entity), action))
    })
}

pub(crate) fn level_event(
    down: &Remaps,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = body;
    let event = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    let position = <[u8; 8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    let data = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    if level_event::ADDED_777.contains(&event) {
        session.count_drop();
        return Ok(Handled::Done);
    }
    if event == level_event::WAX_ON {
        let at = BlockPos::decode(&mut position.as_slice()).map_err(|_| MALFORMED)?;
        particle::burst(
            out,
            &mut session.edits,
            particle::Burst {
                particle: down
                    .to
                    .particle_types
                    .and_then(|types| types.id(ParticleType::WaxOn))
                    .ok_or(TranslateError::Internal)?,
                at: [at.x, at.y, at.z].map(|axis| f64::from(axis) + 0.5),
                spread: [WAX_SPREAD; 3],
                speed: 0.0,
                count: WAX_COUNT,
            },
        )?;
        return Ok(Handled::Done);
    }
    let data = if level_event::BLOCK_STATE_777.contains(&event) {
        let state = u32::try_from(data).map_err(|_| MALFORMED)?;
        i32::try_from(down.block_state.map(state)?).map_err(|_| TranslateError::Internal)?
    } else {
        data
    };
    out.edit(&mut session.edits, target::LEVEL_EVENT, body, |e| {
        e.bytes(size_of::<i32>())?;
        e.bytes(position.len())?;
        let source = e.read::<i32>()?;
        if *source.value() != data {
            e.replace(&source, &data)?;
        }
        Ok(())
    })?;
    Ok(Handled::Done)
}

fn explosion(
    hop: &HopContext,
    stacks: &mut Stacks<'_>,
    play_sound: u8,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(32)?;
    if e.read::<u8>()?.value() != &0 {
        e.bytes(24)?;
    }
    particle::particle(stacks, e)?;
    let sound = e.span(|e| map_sound(stacks, e))?;
    if play_sound == 0 {
        let empty = hop.older.empty_sound().ok_or(TranslateError::Internal)?;
        let holder =
            i32::try_from(empty.saturating_add(1)).map_err(|_| TranslateError::Internal)?;
        e.replace(&sound, &VarInt(holder))?;
    }
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle::particle(stacks, e)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

pub(crate) fn player_chat(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::PLAYER_CHAT, body, |e| {
        degraded = HOVERS.player_chat(e, bit_set)?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(Handled::Done)
}

pub(crate) fn award_stats(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let custom = c.hop.down.registry(CUSTOM_STAT)?;
    let newer = HOVERS
        .layouts
        .and_then(|pair| pair.newer.custom_stats)
        .ok_or(TranslateError::Internal)?;
    award_stats_merged_with(c, frame, |value| {
        let value = if newer.key(value) == Some(CustomStat::SleepInStrawBed) {
            newer.id(CustomStat::SleepInBed).unwrap_or(value)
        } else {
            value
        };
        custom.get(value)
    })
}

pub(crate) fn map_item_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let decoration = hop.down.registry(MAP_DECORATION_TYPE)?;
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::MAP_ITEM_DATA, body, |e| {
        degraded = HOVERS.map_item_data(e, |e| e.map_var_int(&decoration).map(drop))?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(Handled::Done)
}
