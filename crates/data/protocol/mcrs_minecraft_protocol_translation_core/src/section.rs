use alloc::vec::Vec;

use mcrs_minecraft_chunk::section::NoiseBiomes;
use mcrs_minecraft_chunk::{DirectWidth, WireContainer};
use mcrs_minecraft_protocol::{Decode, VarLong};

use crate::cursor::Cursor;
use crate::remap::Remap;
use crate::translate_error::{MALFORMED, TranslateError};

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
