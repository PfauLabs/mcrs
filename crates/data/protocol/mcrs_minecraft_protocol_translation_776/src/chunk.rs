use alloc::vec::Vec;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_chunk::direct_bits;
use mcrs_minecraft_chunk::section::{Blocks, SectionKind};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, HopContext, Malformed, Records, Remap, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    SECTION_COUNTS_BYTES, copy_biomes, map_block_states,
};

use crate::block_entity;

const CELLS: usize = Blocks::ENTRY_COUNT;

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
            let written = out.edit(
                &mut session.edits,
                v776::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
                body,
                |e| level_chunk(e, &mut sections, &hop.down.block_state, width, degraded),
            );
            session.scratch = sections;
            written?;
            Ok(true)
        }
        v777::play_clientbound::LIGHT_UPDATE => {
            out.edit(
                &mut session.edits,
                v776::play_clientbound::LIGHT_UPDATE,
                body,
                |e| {
                    e.read::<VarInt>()?;
                    e.read::<VarInt>()?;
                    light(e)
                },
            )?;
            Ok(true)
        }
        v777::play_clientbound::BLOCK_ENTITY_DATA => {
            let degraded = &mut session.counters.degraded;
            out.edit(
                &mut session.edits,
                v776::play_clientbound::BLOCK_ENTITY_DATA,
                body,
                |e| {
                    e.bytes(POSITION_BYTES)?;
                    e.read::<VarInt>()?;
                    nbt(e, degraded)
                },
            )?;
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
    e: &mut Editor<'_, '_>,
    sections: &mut Vec<u8>,
    states: &Remap,
    width: u32,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    e.bytes(2 * size_of::<i32>())?;
    for _ in 0..*e.length()?.value() {
        e.read::<VarInt>()?;
        let longs = *e.length()?.value();
        e.bytes(longs.checked_mul(8).ok_or_else(malformed)?)?;
    }
    let data = e.span(|e| {
        let len = *e.length()?.value();
        e.bytes(len).map(|data| *data.value())
    })?;
    let mut input = *data.value();
    sections.clear();
    while !input.is_empty() {
        let (counts, rest) = input
            .split_at_checked(SECTION_COUNTS_BYTES)
            .ok_or_else(malformed)?;
        input = rest;
        sections.extend_from_slice(counts);
        block_states(&mut input, sections, states, width)?;
        copy_biomes(&mut input, sections)?;
    }
    let len = i32::try_from(sections.len()).map_err(|_| malformed())?;
    e.replace(&data, &(VarInt(len), RawBytes(sections)))?;
    for _ in 0..*e.length()?.value() {
        e.bytes(BLOCK_ENTITY_HEADER_BYTES)?;
        e.read::<VarInt>()?;
        nbt(e, degraded)?;
    }
    light(e)
}

fn block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    width: u32,
) -> Result<(), TranslateError> {
    let declared = u32::from(*input.first().ok_or_else(malformed)?);
    if declared > Blocks::MAX_INDIRECT_BITS {
        return direct_block_states(input, out, declared, width, states);
    }
    map_block_states(input, out, states)
}

fn direct_block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    declared: u32,
    width: u32,
    states: &Remap,
) -> Result<(), TranslateError> {
    if declared > MAX_DIRECT_BITS {
        return Err(malformed());
    }
    *input = input.get(1..).ok_or_else(malformed)?;
    let source_per_long = usize::try_from(u64::BITS / declared).map_err(|_| malformed())?;
    let longs = CELLS
        .checked_add(source_per_long.saturating_sub(1))
        .and_then(|cells| cells.checked_div(source_per_long))
        .ok_or_else(malformed)?;
    let (words, rest) = input
        .split_at_checked(longs.checked_mul(WORD_BYTES).ok_or_else(malformed)?)
        .ok_or_else(malformed)?;
    *input = rest;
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
        packed |= u64::from(states.map_cell(id)?) << slot_shift;
        slot += 1;
        if slot == target_per_long || cell + 1 == CELLS {
            out.extend_from_slice(&packed.to_be_bytes());
            packed = 0;
            slot = 0;
        }
    }
    Ok(())
}

fn nbt(e: &mut Editor<'_, '_>, degraded: &mut u64) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_TAG) {
        return e.bytes(1).map(drop);
    }
    let mut compound =
        without_nbt_budget(|| NbtCompound::decode(&mut rest)).map_err(|_| malformed())?;
    let field = e.read_to(rest)?;
    *degraded = degraded.saturating_add(block_entity::down(&mut compound));
    e.replace(&field, &compound)
}

fn light(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    for _ in 0..BIT_SETS {
        bit_set(e)?;
    }
    Ok(())
}

pub(crate) fn bit_set(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let length = e.read::<VarInt>()?;
    let bytes = usize::try_from(length.value().0).map_err(|_| malformed())?;
    let words = bytes
        .checked_div(WORD_BYTES)
        .zip(bytes.checked_rem(WORD_BYTES))
        .map(|(whole, part)| whole.saturating_add(usize::from(part != 0)))
        .ok_or_else(malformed)?;
    e.replace(
        &length,
        &VarInt(i32::try_from(words).map_err(|_| malformed())?),
    )?;
    for word in 0..words {
        let remaining = bytes.saturating_sub(word.saturating_mul(WORD_BYTES));
        let word = e.bytes(remaining.min(WORD_BYTES))?;
        let mut little = [0u8; WORD_BYTES];
        for (slot, byte) in little.iter_mut().zip(*word.value()) {
            *slot = *byte;
        }
        e.replace(&word, &u64::from_le_bytes(little))?;
    }
    Ok(())
}

fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Body)
}
