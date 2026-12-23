use mcrs_minecraft_chunk::NON_AIR_COUNT_BYTES;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{HopContext, Records, SessionState, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    SectionCounts, block_entities, block_entity_types, map_chunk_sections,
};

use crate::body;

pub(crate) fn level_chunk(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let types = block_entity_types(hop)?;
    let scratch = &mut session.scratch;
    let degraded = &mut session.counters.degraded;
    out.edit_changed(
        &mut session.edits,
        target::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            map_chunk_sections(
                e,
                scratch,
                &hop.down.block_state,
                SectionCounts {
                    read: NON_AIR_COUNT_BYTES,
                    kept: NON_AIR_COUNT_BYTES,
                },
            )?;
            block_entities(e, &types, body::saved, |_, _| Ok(0), degraded)
        },
    )
}
