use alloc::vec::Vec;

use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, MapError, WireContainer};
use mcrs_minecraft_protocol::VarLong;

use mcrs_minecraft_protocol_translation_core::Editor;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};

pub const SECTION_COUNTS_BYTES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionCounts {
    pub read: usize,
    pub kept: usize,
}

const LOCAL_BITS: u32 = 12;

const LOCAL_MASK: i64 = (1 << LOCAL_BITS) - 1;

pub fn map_sections(
    data: &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    counts: SectionCounts,
) -> Result<(), TranslateError> {
    map_sections_with(data, out, states, counts, copy_biomes)
}

pub fn map_sections_with(
    data: &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    counts: SectionCounts,
    mut biomes: impl FnMut(&mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let mut input = data;
    while !input.is_empty() {
        let (read, rest) = input.split_at_checked(counts.read).ok_or(MALFORMED)?;
        input = rest;
        out.extend_from_slice(read.get(..counts.kept).ok_or(MALFORMED)?);
        map_block_states(&mut input, out, states)?;
        biomes(&mut input, out)?;
    }
    Ok(())
}

pub fn copy_biomes(input: &mut &[u8], out: &mut Vec<u8>) -> Result<(), TranslateError> {
    let start = *input;
    WireContainer::read::<NoiseBiomes>(input, DirectWidth::Declared).map_err(|_| MALFORMED)?;
    out.extend_from_slice(
        start
            .get(..start.len().saturating_sub(input.len()))
            .ok_or(TranslateError::Internal)?,
    );
    Ok(())
}

pub fn map_block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
) -> Result<(), TranslateError> {
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped(out, |id| states.map_cell(id))
        .map_err(translate_error)
}

pub fn map_block_states_direct(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    direct_bits: u32,
) -> Result<(), TranslateError> {
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped_direct(out, direct_bits, |id| states.map_cell(id))
        .map_err(translate_error)
}

fn translate_error(error: MapError<TranslateError>) -> TranslateError {
    match error {
        MapError::Map(error) => error,
        MapError::Container(_) => TranslateError::Internal,
    }
}

pub fn map_section_updates(e: &mut Editor<'_, '_>, states: &Remap) -> Result<(), TranslateError> {
    e.bytes(size_of::<i64>())?;
    let entries = e.length()?;
    for _ in 0..*entries.value() {
        let entry = e.read::<VarLong>()?;
        let VarLong(value) = *entry.value();
        let source = u32::try_from(value >> LOCAL_BITS).map_err(|_| MALFORMED)?;
        let target = states.map(source)?;
        if target != source {
            let state = i64::from(target);
            e.replace(
                &entry,
                &VarLong((state << LOCAL_BITS) | (value & LOCAL_MASK)),
            )?;
        }
    }
    Ok(())
}
