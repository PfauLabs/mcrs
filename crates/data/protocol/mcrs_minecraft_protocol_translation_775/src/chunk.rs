use alloc::vec::Vec;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol::{Decode, VarLong};
use mcrs_voxel::{LocalPos, SectionPos};

use mcrs_minecraft_protocol_translation_core::ids::{v775 as target, v776 as source};
use mcrs_minecraft_protocol_translation_core::{
    Dimensions, Edits, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    SECTION_COUNTS_BYTES, block_entities, block_entity_data, block_entity_types, copy_biomes,
    map_block_states, map_section_updates,
};

use crate::block_entity;
use crate::body;
use crate::data::SOURCE_ONLY_ENTITY_BLOCKS;

const POSITION_BYTES: usize = 8;

const BLOCK_EVENT_HEAD: usize = 10;

const SECTION_LOCAL_BITS: u32 = 12;

const BLOCK_STATE_EVENTS: [i32; 2] = [2001, 3008];

const SULFUR_SPIKE_LANDS: i32 = 1052;

const POINTED_DRIPSTONE_LANDS: i32 = 1045;

pub(crate) fn configure(
    dimensions: &mut Dimensions,
    id: i32,
    body: &[u8],
) -> Result<(), TranslateError> {
    if id == source::configuration_clientbound::REGISTRY_DATA {
        dimensions.read_dimension_types(body)?;
    }
    Ok(())
}

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    match id {
        source::play_clientbound::LOGIN => {
            session.dimensions.enter_login(body)?;
            Ok(false)
        }
        source::play_clientbound::RESPAWN => {
            session.dimensions.enter_respawn(body)?;
            Ok(false)
        }
        source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT => {
            level_chunk(hop, session, body, out).map(|()| true)
        }
        source::play_clientbound::BLOCK_ENTITY_DATA => block_entity_data(
            hop,
            session,
            target::play_clientbound::BLOCK_ENTITY_DATA,
            body::keys,
            body,
            out,
        )
        .map(|()| true),
        source::play_clientbound::BLOCK_UPDATE => {
            block_update(hop, &mut session.edits, body, out).map(|()| true)
        }
        source::play_clientbound::SECTION_BLOCKS_UPDATE => {
            section_blocks_update(hop, &mut session.edits, body, out).map(|()| true)
        }
        source::play_clientbound::BLOCK_EVENT => block_event(hop, session, body, out),
        source::play_clientbound::LEVEL_EVENT => {
            level_event(hop, &mut session.edits, body, out).map(|()| true)
        }
        _ => Ok(false),
    }
}

fn level_chunk(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let min_y = session
        .dimensions
        .level_min_y
        .ok_or(TranslateError::Internal)?;
    let types = block_entity_types(hop)?;
    let mut scratch = core::mem::take(&mut session.scratch);
    let degraded = &mut session.counters.degraded;
    let written = out.edit(
        &mut session.edits,
        target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            e.bytes(2 * size_of::<i32>())?;
            for _ in 0..*e.length()?.value() {
                e.read::<VarInt>()?;
                let longs = *e.length()?.value();
                e.bytes(longs.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
            }
            let data = e.span(|e| {
                let len = *e.length()?.value();
                e.bytes(len).map(|data| *data.value())
            })?;
            scratch.clear();
            sections(data.value(), &mut scratch, &hop.down.block_state)?;
            let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
            e.replace(&data, &(VarInt(len), RawBytes(&scratch)))?;
            let sections = *data.value();
            block_entities(
                e,
                &types,
                body::keys,
                |e, count| block_entity::bed_entries(sections, min_y, e, count),
                degraded,
            )
        },
    );
    session.scratch = scratch;
    written
}

fn sections(data: &[u8], out: &mut Vec<u8>, states: &Remap) -> Result<(), TranslateError> {
    let mut input = data;
    while !input.is_empty() {
        let (counts, rest) = input
            .split_at_checked(SECTION_COUNTS_BYTES)
            .ok_or(MALFORMED)?;
        input = rest;
        out.extend_from_slice(counts);
        map_block_states(&mut input, out, states)?;
        copy_biomes(&mut input, out)?;
    }
    Ok(())
}

fn block_update(
    hop: &HopContext,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let (mut head, mut input) = body.split_at_checked(POSITION_BYTES).ok_or(MALFORMED)?;
    let state = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    out.edit(edits, target::play_clientbound::BLOCK_UPDATE, body, |e| {
        e.bytes(POSITION_BYTES)?;
        e.map_var_int(&hop.down.block_state).map(drop)
    })?;
    if block_entity::is_bed(state) {
        let position = mcrs_voxel::BlockPos::decode(&mut head).map_err(|_| MALFORMED)?;
        block_entity::bed_data(edits, out, position)?;
    }
    Ok(())
}

fn section_blocks_update(
    hop: &HopContext,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(
        edits,
        target::play_clientbound::SECTION_BLOCKS_UPDATE,
        body,
        |e| map_section_updates(e, &hop.down.block_state),
    )?;
    let mut input = body;
    let section = SectionPos::decode(&mut input).map_err(|_| MALFORMED)?;
    let entries = usize::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    for _ in 0..entries {
        let VarLong(entry) = VarLong::decode(&mut input).map_err(|_| MALFORMED)?;
        let state = u32::try_from(entry >> SECTION_LOCAL_BITS).map_err(|_| MALFORMED)?;
        if !block_entity::is_bed(state) {
            continue;
        }
        let [x, y, z] = [8, 0, 4].map(|shift| ((entry >> shift) & 15) as u8);
        block_entity::bed_data(edits, out, section.block_at(LocalPos::new(x, y, z)))?;
    }
    Ok(())
}

fn block_event(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body.get(BLOCK_EVENT_HEAD..).ok_or(MALFORMED)?;
    let block = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    if SOURCE_ONLY_ENTITY_BLOCKS.binary_search(&block).is_ok() {
        session.count_drop();
        return Ok(true);
    }
    out.edit(
        &mut session.edits,
        target::play_clientbound::BLOCK_EVENT,
        body,
        |e| {
            e.bytes(BLOCK_EVENT_HEAD)?;
            e.map_var_int(&hop.down.block).map(drop)
        },
    )?;
    Ok(true)
}

fn level_event(
    hop: &HopContext,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let event = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    let (position, mut input) = input.split_at_checked(POSITION_BYTES).ok_or(MALFORMED)?;
    let data = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    let mapped = if event == SULFUR_SPIKE_LANDS {
        POINTED_DRIPSTONE_LANDS
    } else {
        event
    };
    let data = if BLOCK_STATE_EVENTS.contains(&event) {
        let state = u32::try_from(data).map_err(|_| MALFORMED)?;
        i32::try_from(hop.down.block_state.map(state)?).map_err(|_| TranslateError::Internal)?
    } else {
        data
    };
    out.edit(edits, target::play_clientbound::LEVEL_EVENT, &[], |e| {
        let here = e.here();
        e.insert(&here, &(mapped, RawBytes(position), data, RawBytes(input)))
    })
}
