use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState, TranslateError};
use mcrs_minecraft_protocol_translation_rules::chunk_sections;
use mcrs_minecraft_protocol_translation_rules::{block_entities, block_entity_types};

use crate::body;

pub(crate) fn level_chunk(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let types = block_entity_types(hop)?;
    let degraded = &mut session.counters.degraded;
    out.edit_changed(
        &mut session.edits,
        target::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            chunk_sections(e)?;
            block_entities(e, &types, body::keys, |_, _| Ok(0), degraded)
        },
    )
}
