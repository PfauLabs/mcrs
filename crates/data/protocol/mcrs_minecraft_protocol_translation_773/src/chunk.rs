use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::ids::{v773 as target, v774 as source};
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::block_entity_nbt;

use crate::saved;

const POSITION_BYTES: usize = 8;
const ENTRY_HEADER_BYTES: usize = 3;

pub(crate) fn down(
    _hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let edits = &mut session.edits;
    let degraded = &mut session.counters.degraded;
    let written = match id {
        source::play_clientbound::LEVEL_CHUNK_WITH_LIGHT => out.edit(
            edits,
            target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            body,
            |e| {
                e.bytes(2 * size_of::<i32>())?;
                for _ in 0..*e.length()?.value() {
                    e.read::<VarInt>()?;
                    let longs = *e.length()?.value();
                    e.bytes(
                        longs
                            .checked_mul(size_of::<i64>())
                            .ok_or(TranslateError::Internal)?,
                    )?;
                }
                let len = *e.length()?.value();
                e.bytes(len)?;
                for _ in 0..*e.length()?.value() {
                    e.bytes(ENTRY_HEADER_BYTES)?;
                    e.read::<VarInt>()?;
                    block_entity(e, degraded)?;
                }
                Ok(())
            },
        ),
        source::play_clientbound::BLOCK_ENTITY_DATA => out.edit(
            edits,
            target::play_clientbound::BLOCK_ENTITY_DATA,
            body,
            |e| {
                e.bytes(POSITION_BYTES)?;
                e.read::<VarInt>()?;
                block_entity(e, degraded)
            },
        ),
        _ => return Ok(false),
    };
    written.map(|()| true)
}

fn block_entity(e: &mut Editor<'_, '_>, degraded: &mut u64) -> Result<(), TranslateError> {
    *degraded =
        degraded.saturating_add(block_entity_nbt(e, |tag| saved::keys(&saved::HOVERS, tag))?);
    Ok(())
}
