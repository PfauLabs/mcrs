use alloc::vec::Vec;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_chunk::section::Blocks;
use mcrs_minecraft_chunk::{DirectWidth, MapError, WireContainer};
use mcrs_minecraft_protocol::{Decode, VarLong};
use mcrs_voxel::{LocalPos, SectionPos};

use mcrs_minecraft_protocol_translation_core::ids::{v775 as target, v776 as source};
use mcrs_minecraft_protocol_translation_core::{
    Dimensions, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError, copy_biomes,
    map_section_updates, read_i32, read_var_int, take,
};

use crate::block_entity;
use crate::block_entity::SECTION_COUNTS_BYTES;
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
        source::play_clientbound::BLOCK_ENTITY_DATA => {
            block_entity::data(hop, session, body, out).map(|()| true)
        }
        source::play_clientbound::BLOCK_UPDATE => block_update(hop, body, out).map(|()| true),
        source::play_clientbound::SECTION_BLOCKS_UPDATE => {
            section_blocks_update(hop, body, out).map(|()| true)
        }
        source::play_clientbound::BLOCK_EVENT => block_event(hop, session, body, out),
        source::play_clientbound::LEVEL_EVENT => level_event(hop, body, out).map(|()| true),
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
    let types = block_entity::types(hop)?;
    let mut scratch = core::mem::take(&mut session.scratch);
    let written = out.rewrite(
        target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |c| {
            c.bytes(2 * size_of::<i32>())?;
            for _ in 0..c.length()? {
                c.var_int()?;
                let longs = c.length()?;
                c.bytes(longs.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
            }
            let at = c.at();
            let data_len = c.length()?;
            let data = c.bytes(data_len)?;
            c.cut(at)?;
            scratch.clear();
            sections(data, &mut scratch, &hop.down.block_state)?;
            c.put_encoded(&VarInt(
                i32::try_from(scratch.len()).map_err(|_| MALFORMED)?,
            ))?;
            c.put(&scratch)?;
            block_entity::entries(c, &types, data, min_y, session)
        },
    );
    session.scratch = scratch;
    written
}

fn sections(data: &[u8], out: &mut Vec<u8>, states: &Remap) -> Result<(), TranslateError> {
    let mut input = data;
    while !input.is_empty() {
        out.extend_from_slice(take(&mut input, SECTION_COUNTS_BYTES)?);
        let container = WireContainer::read::<Blocks>(&mut input, DirectWidth::Declared)
            .map_err(|_| MALFORMED)?;
        container
            .write_mapped(&mut *out, |id: u16| {
                u16::try_from(states.map(u32::from(id))?).map_err(|_| TranslateError::Internal)
            })
            .map_err(|error| match error {
                MapError::Map(error) => error,
                MapError::Container(_) => TranslateError::Internal,
            })?;
        copy_biomes(&mut input, out)?;
    }
    Ok(())
}

fn block_update(
    hop: &HopContext,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let mut head = take(&mut input, POSITION_BYTES)?;
    let state = u32::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
    out.rewrite(target::play_clientbound::BLOCK_UPDATE, body, |c| {
        c.bytes(POSITION_BYTES)?;
        c.map_var_int(&hop.down.block_state).map(drop)
    })?;
    if block_entity::is_bed(state) {
        let position = mcrs_voxel::BlockPos::decode(&mut head).map_err(|_| MALFORMED)?;
        block_entity::bed_data(out, position)?;
    }
    Ok(())
}

fn section_blocks_update(
    hop: &HopContext,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.rewrite(target::play_clientbound::SECTION_BLOCKS_UPDATE, body, |c| {
        map_section_updates(c, &hop.down.block_state)
    })?;
    let mut input = body;
    let section = SectionPos::decode(&mut input).map_err(|_| MALFORMED)?;
    let entries = usize::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
    for _ in 0..entries {
        let VarLong(entry) = VarLong::decode(&mut input).map_err(|_| MALFORMED)?;
        let state = u32::try_from(entry >> SECTION_LOCAL_BITS).map_err(|_| MALFORMED)?;
        if !block_entity::is_bed(state) {
            continue;
        }
        let [x, y, z] = [8, 0, 4].map(|shift| ((entry >> shift) & 15) as u8);
        block_entity::bed_data(out, section.block_at(LocalPos::new(x, y, z)))?;
    }
    Ok(())
}

fn block_event(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    take(&mut input, BLOCK_EVENT_HEAD)?;
    let block = u32::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
    if SOURCE_ONLY_ENTITY_BLOCKS.binary_search(&block).is_ok() {
        session.count_drop();
        return Ok(true);
    }
    out.rewrite(target::play_clientbound::BLOCK_EVENT, body, |c| {
        c.bytes(BLOCK_EVENT_HEAD)?;
        c.map_var_int(&hop.down.block).map(drop)
    })?;
    Ok(true)
}

fn level_event(hop: &HopContext, body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    let mut input = body;
    let event = read_i32(&mut input)?;
    let position = take(&mut input, POSITION_BYTES)?;
    let data = read_i32(&mut input)?;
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
    out.packet(target::play_clientbound::LEVEL_EVENT, |buf| {
        buf.put(&mapped.to_be_bytes())?;
        buf.put(position)?;
        buf.put(&data.to_be_bytes())?;
        buf.put(input)?;
        Ok(())
    })
}
