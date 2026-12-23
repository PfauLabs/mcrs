use alloc::vec::Vec;

use mcrs_minecraft_chunk::{NON_AIR_COUNT_BYTES, SECTION_COUNTS_BYTES};

use mcrs_minecraft_protocol_translation_core::{Frame, HopContext, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entities_counted};
use mcrs_minecraft_protocol_translation_rules::{SectionCounts, map_chunk_sections};

use crate::body;
use crate::state::State;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774 as clientbound_target;

const SECTIONS: SectionCounts = SectionCounts {
    read: SECTION_COUNTS_BYTES,
    kept: NON_AIR_COUNT_BYTES,
};

pub(crate) fn level_chunk_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    level_chunk(
        c.hop,
        c.rebuilt,
        &mut session.counters.degraded,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

fn level_chunk(
    hop: &HopContext,
    rebuilt: &mut Vec<u8>,
    degraded: &mut u64,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(
        clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
        body,
        |e| {
            map_chunk_sections(e, rebuilt, &hop.down.block_state, SECTIONS)?;
            block_entities_counted(e, degraded, body::keys)
        },
    )
}
