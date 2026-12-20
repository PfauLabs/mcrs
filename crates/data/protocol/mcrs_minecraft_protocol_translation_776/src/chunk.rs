use alloc::vec::Vec;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_chunk::section::Blocks;
use mcrs_minecraft_chunk::{
    BIT_SET_WORD_BYTES, BLOCK_ENTITY_HEADER_BYTES, DirectWidth, LIGHT_BIT_SETS, MapError,
    POSITION_BYTES, SECTION_COUNTS_BYTES, WireContainer, direct_bits,
};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, Frame, HopContext, MALFORMED, Remap, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::copy_biomes;

use crate::block_entity;
use crate::state::State;

const END_TAG: u8 = 0;

pub(crate) fn level_chunk_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let hop = c.hop;
    let session = &mut *c.session;
    let width = state_width(hop)?;
    let mut sections = core::mem::take(&mut session.scratch);
    let degraded = &mut session.counters.degraded;
    let written = c.out.edit(
        &mut session.edits,
        clientbound_v776::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        frame.body,
        |e| level_chunk(e, &mut sections, &hop.down.block_state, width, degraded),
    );
    session.scratch = sections;
    written?;
    Ok(Handled::Done)
}

pub(crate) fn light_update(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.out.edit(
        &mut c.session.edits,
        clientbound_v776::play_clientbound::LIGHT_UPDATE,
        frame.body,
        |e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            light(e)
        },
    )?;
    Ok(Handled::Done)
}

pub(crate) fn block_entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let degraded = &mut session.counters.degraded;
    c.out.edit(
        &mut session.edits,
        clientbound_v776::play_clientbound::BLOCK_ENTITY_DATA,
        frame.body,
        |e| {
            e.bytes(POSITION_BYTES)?;
            e.read::<VarInt>()?;
            nbt(e, degraded)
        },
    )?;
    Ok(Handled::Done)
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

fn map_block_states_direct(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    direct_bits: u32,
) -> Result<(), TranslateError> {
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped_direct(out, direct_bits, |id| states.map_cell(id))
        .map_err(|error| match error {
            MapError::Map(error) => error,
            MapError::Container(_) => TranslateError::Internal,
        })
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
    for _ in 0..LIGHT_BIT_SETS {
        bit_set(e)?;
    }
    Ok(())
}

pub(crate) fn bit_set(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let length = e.read::<VarInt>()?;
    let bytes = usize::try_from(length.value().0).map_err(|_| MALFORMED)?;
    let words = bytes
        .checked_div(BIT_SET_WORD_BYTES)
        .zip(bytes.checked_rem(BIT_SET_WORD_BYTES))
        .map(|(whole, part)| whole.saturating_add(usize::from(part != 0)))
        .ok_or(MALFORMED)?;
    e.replace(
        &length,
        &VarInt(i32::try_from(words).map_err(|_| MALFORMED)?),
    )?;
    for word in 0..words {
        let remaining = bytes.saturating_sub(word.saturating_mul(BIT_SET_WORD_BYTES));
        let word = e.bytes(remaining.min(BIT_SET_WORD_BYTES))?;
        let mut little = [0u8; BIT_SET_WORD_BYTES];
        for (slot, byte) in little.iter_mut().zip(*word.value()) {
            *slot = *byte;
        }
        e.replace(&word, &u64::from_le_bytes(little))?;
    }
    Ok(())
}
