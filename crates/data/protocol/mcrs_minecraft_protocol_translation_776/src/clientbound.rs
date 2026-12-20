use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::{BLOCK_EVENT_HEAD, BLOCK_STATE_EVENTS};
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_protocol_translation_core::Frame;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, Edits, HopContext, MALFORMED, Records, Registry, Remap, Remaps, SessionState,
    TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::{
    award_stats_merged, map_section_updates, map_sound,
};

use crate::body::HOVERS;
use crate::chunk::bit_set;
use crate::particle;
use crate::state::State;
use mcrs_minecraft_protocol_translation_core::registry_ids::v777 as newer;
use mcrs_minecraft_protocol_translation_rules::Stacks;

const NO_GAME_MODE: u8 = 0xFF;
const CUSTOM_STAT: &str = "minecraft:custom_stat";
const MAP_DECORATION_TYPE: &str = "minecraft:map_decoration_type";

const ANIMATE_MAIN_HAND: u8 = 0;
const ANIMATE_OFF_HAND: u8 = 3;

const WAX_EVENT: i32 = 3003;
const WAX_COUNT: i32 = 4;
const WAX_SPREAD: f32 = 0.35;
const DROPPED_EVENTS: [i32; 9] = [1053, 1054, 2014, 2015, 2016, 2017, 2018, 2019, 2020];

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

pub(crate) fn block_update(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(
            &mut c.session.edits,
            target::BLOCK_UPDATE,
            frame.body,
            |e| {
                e.bytes(8)?;
                e.map_var_int(&down.block_state).map(drop)
            },
        )
        .map(|()| Handled::Done)
}

pub(crate) fn section_blocks_update(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(
            &mut c.session.edits,
            target::SECTION_BLOCKS_UPDATE,
            frame.body,
            |e| map_section_updates(e, &down.block_state),
        )
        .map(|()| Handled::Done)
}

pub(crate) fn block_event(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(&mut c.session.edits, target::BLOCK_EVENT, frame.body, |e| {
            e.bytes(BLOCK_EVENT_HEAD)?;
            e.map_var_int(&down.block).map(drop)
        })
        .map(|()| Handled::Done)
}

pub(crate) fn sound(
    c: &mut Ctx<'_, State>,
    packet: i32,
    body: &[u8],
) -> Result<Handled, TranslateError> {
    let down = &c.hop.down;
    c.out
        .edit(&mut c.session.edits, packet, body, |e| {
            map_sound(e, &down.sound_event)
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
            0 => NO_GAME_MODE,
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
    if DROPPED_EVENTS.contains(&event) {
        session.count_drop();
        return Ok(Handled::Done);
    }
    if event == WAX_EVENT {
        let [x, y, z] = block_center(i64::from_be_bytes(position));
        particle::burst(
            out,
            &mut session.edits,
            particle::Burst {
                particle: particle::WAX_ON,
                at: [x, y, z],
                spread: [WAX_SPREAD; 3],
                speed: 0.0,
                count: WAX_COUNT,
            },
        )?;
        return Ok(Handled::Done);
    }
    let data = if BLOCK_STATE_EVENTS.contains(&event) {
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

fn block_center(position: i64) -> [f64; 3] {
    let x = position >> 38;
    let y = (position << 52) >> 52;
    let z = (position << 26) >> 38;
    [x, y, z].map(|axis| axis as f64 + 0.5)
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
    let sound = e.span(|e| map_sound(e, &hop.down.sound_event))?;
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
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let custom = Registry::named(CUSTOM_STAT).ok_or(TranslateError::Internal)?;
    let custom = Remap::new(hop.newer, hop.older, Domain::Registry(custom))
        .map_err(|_| TranslateError::Internal)?;
    award_stats_merged(
        &hop.down,
        &mut session.edits,
        &mut session.scratch,
        target::AWARD_STATS,
        body,
        out,
        |value| {
            custom.get(if value == newer::custom_stat::SLEEP_IN_STRAW_BED {
                newer::custom_stat::SLEEP_IN_BED
            } else {
                value
            })
        },
    )?;
    Ok(Handled::Done)
}

pub(crate) fn map_item_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let decoration = Registry::named(MAP_DECORATION_TYPE).ok_or(TranslateError::Internal)?;
    let decoration = Remap::new(hop.newer, hop.older, Domain::Registry(decoration))
        .map_err(|_| TranslateError::Internal)?;
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::MAP_ITEM_DATA, body, |e| {
        degraded = HOVERS.map_item_data(e, |e| e.map_var_int(&decoration).map(drop))?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(Handled::Done)
}
