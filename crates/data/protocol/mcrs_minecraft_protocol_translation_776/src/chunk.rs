use alloc::vec::Vec;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::POSITION_BYTES;

use mcrs_minecraft_chunk::direct_bits;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    SECTION_COUNTS_BYTES, copy_biomes, map_block_states_direct,
};

use crate::block_entity;

const BLOCK_ENTITY_HEADER_BYTES: usize = 3;

const WORD_BYTES: usize = 8;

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
        e.bytes(longs.checked_mul(8).ok_or(MALFORMED)?)?;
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
            .ok_or(MALFORMED)?;
        input = rest;
        sections.extend_from_slice(counts);
        map_block_states_direct(&mut input, sections, states, width)?;
        copy_biomes(&mut input, sections)?;
    }
    let len = i32::try_from(sections.len()).map_err(|_| MALFORMED)?;
    e.replace(&data, &(VarInt(len), RawBytes(sections)))?;
    for _ in 0..*e.length()?.value() {
        e.bytes(BLOCK_ENTITY_HEADER_BYTES)?;
        e.read::<VarInt>()?;
        nbt(e, degraded)?;
    }
    light(e)
}

fn nbt(e: &mut Editor<'_, '_>, degraded: &mut u64) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_TAG) {
        return e.bytes(1).map(drop);
    }
    let mut compound =
        without_nbt_budget(|| NbtCompound::decode(&mut rest)).map_err(|_| MALFORMED)?;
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
    let bytes = usize::try_from(length.value().0).map_err(|_| MALFORMED)?;
    let words = bytes
        .checked_div(WORD_BYTES)
        .zip(bytes.checked_rem(WORD_BYTES))
        .map(|(whole, part)| whole.saturating_add(usize::from(part != 0)))
        .ok_or(MALFORMED)?;
    e.replace(
        &length,
        &VarInt(i32::try_from(words).map_err(|_| MALFORMED)?),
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
