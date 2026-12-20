use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{block_entities, block_entity_types};

use crate::body;

pub(crate) fn level_chunk(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let types = block_entity_types(hop)?;
    let degraded = &mut session.counters.degraded;
    out.edit(
        &mut session.edits,
        target::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            e.bytes(2 * size_of::<i32>())?;
            for _ in 0..*e.length()?.value() {
                e.read::<VarInt>()?;
                let longs = *e.length()?.value();
                e.bytes(longs.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
            }
            let len = *e.length()?.value();
            e.bytes(len)?;
            block_entities(e, &types, body::keys, |_, _| Ok(0), degraded)
        },
    )
}
