use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::chunk_sections;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entities_counted};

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
        .edit_changed(
            &mut session.edits,
            clientbound_target::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
            frame.body,
            |e| {
                chunk_sections(e)?;
                block_entities_counted(e, degraded, |tag| saved::keys(&saved::HOVERS, tag))
            },
        )
        .map(Handled::edited)
}
