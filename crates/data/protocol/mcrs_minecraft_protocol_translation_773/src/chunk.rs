use mcrs_minecraft_chunk::{BLOCK_ENTITY_HEADER_BYTES, POSITION_BYTES};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entity_counted};

use crate::saved;
use crate::state::State;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773 as clientbound_target;

pub(crate) fn level_chunk(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let degraded = &mut session.counters.degraded;
    c.out
        .edit(
            &mut session.edits,
            clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            frame.body,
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
                    e.bytes(BLOCK_ENTITY_HEADER_BYTES)?;
                    e.read::<VarInt>()?;
                    block_entity_counted(e, degraded, |tag| saved::keys(&saved::HOVERS, tag))?;
                }
                Ok(())
            },
        )
        .map(|()| Handled::Done)
}

pub(crate) fn block_entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let degraded = &mut session.counters.degraded;
    c.out
        .edit(
            &mut session.edits,
            clientbound_target::play_clientbound::BLOCK_ENTITY_DATA,
            frame.body,
            |e| {
                e.bytes(POSITION_BYTES)?;
                e.read::<VarInt>()?;
                block_entity_counted(e, degraded, |tag| saved::keys(&saved::HOVERS, tag))
            },
        )
        .map(|()| Handled::Done)
}
