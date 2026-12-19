use alloc::vec::Vec;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_chunk::section::{Blocks, SectionKind};
use mcrs_minecraft_chunk::{DirectWidth, MapError, WireContainer, direct_bits};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Domain, HopContext, Malformed, Records, Remap, SessionState, TranslateError,
    copy_biomes, take,
};

use crate::block_entity;

const CELLS: usize = Blocks::ENTRY_COUNT;

const SECTION_COUNTS_BYTES: usize = 4;

const BLOCK_ENTITY_HEADER_BYTES: usize = 3;

const POSITION_BYTES: usize = 8;

const WORD_BYTES: usize = 8;

const MAX_DIRECT_BITS: u32 = 16;

const END_TAG: u8 = 0;

const BIT_SETS: usize = 4;

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    match id {
        v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT => {
            let width = state_width(hop)?;
            let mut sections = core::mem::take(&mut session.scratch);
            let degraded = &mut session.counters.degraded;
            let written = out.rewrite(v776::play_clientbound::LEVEL_CHUNK_WITH_LIGHT, body, |c| {
                level_chunk(c, &mut sections, &hop.down.block_state, width, degraded)
            });
            session.scratch = sections;
            written?;
            Ok(true)
        }
        v777::play_clientbound::LIGHT_UPDATE => {
            out.rewrite(v776::play_clientbound::LIGHT_UPDATE, body, |c| {
                c.var_int()?;
                c.var_int()?;
                light(c)
            })?;
            Ok(true)
        }
        v777::play_clientbound::BLOCK_ENTITY_DATA => {
            out.rewrite(v776::play_clientbound::BLOCK_ENTITY_DATA, body, |c| {
                c.bytes(POSITION_BYTES)?;
                c.var_int()?;
                nbt(c, &mut session.counters.degraded)
            })?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn state_width(hop: &HopContext) -> Result<u32, TranslateError> {
    let len = hop
        .older
        .domain_len(Domain::BlockState)
        .ok_or(TranslateError::Internal)?;
    let len = usize::try_from(len).map_err(|_| TranslateError::Internal)?;
    Ok(direct_bits(len))
}

fn level_chunk(
    c: &mut Cursor<'_, '_>,
    sections: &mut Vec<u8>,
    states: &Remap,
    width: u32,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    c.bytes(2 * size_of::<i32>())?;
    for _ in 0..c.length()? {
        c.var_int()?;
        let longs = c.length()?;
        c.bytes(longs.checked_mul(8).ok_or_else(malformed)?)?;
    }
    let at = c.at();
    let data_len = c.length()?;
    let mut data = c.bytes(data_len)?;
    c.cut(at)?;
    sections.clear();
    while !data.is_empty() {
        sections.extend_from_slice(take(&mut data, SECTION_COUNTS_BYTES)?);
        block_states(&mut data, sections, states, width)?;
        copy_biomes(&mut data, sections)?;
    }
    c.put_encoded(&VarInt(
        i32::try_from(sections.len()).map_err(|_| malformed())?,
    ))?;
    c.put(sections)?;
    for _ in 0..c.length()? {
        c.bytes(BLOCK_ENTITY_HEADER_BYTES)?;
        c.var_int()?;
        nbt(c, degraded)?;
    }
    light(c)
}

fn block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    width: u32,
) -> Result<(), TranslateError> {
    let declared = u32::from(*input.first().ok_or_else(malformed)?);
    let map = |id: u16| -> Result<u16, TranslateError> {
        u16::try_from(states.map(u32::from(id))?).map_err(|_| TranslateError::Internal)
    };
    if declared > Blocks::MAX_INDIRECT_BITS {
        return direct_block_states(input, out, declared, width, map);
    }
    let container =
        WireContainer::read::<Blocks>(input, DirectWidth::Declared).map_err(|_| malformed())?;
    container
        .write_mapped(out, map)
        .map_err(|error| match error {
            MapError::Map(error) => error,
            MapError::Container(_) => TranslateError::Internal,
        })
}

fn direct_block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    declared: u32,
    width: u32,
    map: impl Fn(u16) -> Result<u16, TranslateError>,
) -> Result<(), TranslateError> {
    if declared > MAX_DIRECT_BITS {
        return Err(malformed());
    }
    take(input, 1)?;
    let source_per_long = usize::try_from(u64::BITS / declared).map_err(|_| malformed())?;
    let longs = CELLS
        .checked_add(source_per_long.saturating_sub(1))
        .and_then(|cells| cells.checked_div(source_per_long))
        .ok_or_else(malformed)?;
    let words = take(input, longs.checked_mul(WORD_BYTES).ok_or_else(malformed)?)?;
    let mask = (1u64 << declared) - 1;
    let target_per_long = usize::try_from(
        u64::BITS
            .checked_div(width)
            .ok_or(TranslateError::Internal)?,
    )
    .map_err(|_| TranslateError::Internal)?;
    out.push(u8::try_from(width).map_err(|_| TranslateError::Internal)?);
    let mut packed = 0u64;
    let mut slot = 0usize;
    for cell in 0..CELLS {
        let word = words
            .get(cell / source_per_long * WORD_BYTES..)
            .and_then(|rest| rest.first_chunk::<WORD_BYTES>())
            .ok_or_else(malformed)?;
        let shift = u32::try_from(cell % source_per_long).map_err(|_| malformed())? * declared;
        let id = u16::try_from((u64::from_be_bytes(*word) >> shift) & mask)
            .map_err(|_| TranslateError::Internal)?;
        let slot_shift = u32::try_from(slot).map_err(|_| TranslateError::Internal)? * width;
        packed |= u64::from(map(id)?) << slot_shift;
        slot += 1;
        if slot == target_per_long || cell + 1 == CELLS {
            out.extend_from_slice(&packed.to_be_bytes());
            packed = 0;
            slot = 0;
        }
    }
    Ok(())
}

fn nbt(c: &mut Cursor<'_, '_>, degraded: &mut u64) -> Result<(), TranslateError> {
    let mut rest = c.rest();
    if rest.first() == Some(&END_TAG) {
        return c.bytes(1).map(drop);
    }
    let at = c.at();
    let mut compound =
        without_nbt_budget(|| NbtCompound::decode(&mut rest)).map_err(|_| malformed())?;
    c.seek(rest)?;
    c.cut(at)?;
    *degraded = degraded.saturating_add(block_entity::down(&mut compound));
    c.put_encoded(&compound)
}

fn light(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    for _ in 0..BIT_SETS {
        bit_set(c)?;
    }
    Ok(())
}

pub(crate) fn bit_set(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let at = c.at();
    let bytes = usize::try_from(c.var_int()?).map_err(|_| malformed())?;
    let set = c.bytes(bytes)?;
    c.cut(at)?;
    c.put_encoded(&VarInt(
        i32::try_from(set.chunks(WORD_BYTES).count()).map_err(|_| malformed())?,
    ))?;
    for word in set.chunks(WORD_BYTES) {
        let mut little = [0u8; WORD_BYTES];
        for (slot, byte) in little.iter_mut().zip(word) {
            *slot = *byte;
        }
        c.put(&u64::from_le_bytes(little).to_be_bytes())?;
    }
    Ok(())
}

fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Body)
}
