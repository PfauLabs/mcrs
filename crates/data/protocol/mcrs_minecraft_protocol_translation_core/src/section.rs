use alloc::vec::Vec;

use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, MapError, WireContainer};
use mcrs_minecraft_protocol::{Decode, VarLong};

use crate::cursor::Cursor;
use crate::editor::Editor;
use crate::remap::Remap;
use crate::translate_error::{MALFORMED, TranslateError};

pub const SECTION_COUNTS_BYTES: usize = 4;

const LOCAL_BITS: u32 = 12;

const LOCAL_MASK: i64 = (1 << LOCAL_BITS) - 1;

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
        .map_err(|error| match error {
            MapError::Map(error) => error,
            MapError::Container(_) => TranslateError::Internal,
        })
}

pub fn map_section_updates(c: &mut Cursor<'_, '_>, states: &Remap) -> Result<(), TranslateError> {
    c.bytes(size_of::<i64>())?;
    let entries = c.length()?;
    for _ in 0..entries {
        let at = c.at();
        let mut rest = c.rest();
        let VarLong(entry) = VarLong::decode(&mut rest).map_err(|_| MALFORMED)?;
        c.seek(rest)?;
        c.cut(at)?;
        let state = u32::try_from(entry >> LOCAL_BITS).map_err(|_| MALFORMED)?;
        let state = i64::from(states.map(state)?);
        c.put_encoded(&VarLong((state << LOCAL_BITS) | (entry & LOCAL_MASK)))?;
    }
    Ok(())
}

pub fn edit_section_updates(e: &mut Editor<'_, '_>, states: &Remap) -> Result<(), TranslateError> {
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
