use alloc::vec::Vec;

use mcrs_minecraft_chunk::WordCount;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, section_biomes};
use mcrs_minecraft_wire::VarInt;

use crate::state::State;

const POSITION_BYTES: usize = 2 * size_of::<i32>();

pub(crate) fn chunks_biomes(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let sections = sections(c.session)?;
    c.out.edit(target::CHUNKS_BIOMES, frame.body, |e| {
        for _ in 0..*e.length()?.value() {
            e.bytes(POSITION_BYTES)?;
            section_data(e, c.rebuilt, |input, out| {
                for _ in 0..sections {
                    section_biomes(input, WordCount::Written, out)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    })?;
    Ok(Handled::Done)
}

fn sections(session: &SessionState) -> Result<usize, TranslateError> {
    let height = session.level_height.ok_or(TranslateError::Internal)?;
    usize::try_from(height >> 4).map_err(|_| TranslateError::Internal)
}

fn section_data(
    e: &mut Editor<'_, '_>,
    rebuilt: &mut Vec<u8>,
    write: impl FnOnce(&mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let data = e.span(|e| {
        let len = *e.length()?.value();
        e.bytes(len).map(|data| *data.value())
    })?;
    rebuilt.clear();
    let mut input: &[u8] = data.value();
    write(&mut input, rebuilt)?;
    let len = i32::try_from(rebuilt.len()).map_err(|_| MALFORMED)?;
    e.replace(&data, &(VarInt(len), RawBytes(rebuilt)))
}
