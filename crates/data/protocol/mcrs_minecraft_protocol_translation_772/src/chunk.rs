use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entity_data};

use crate::body;
use crate::state::State;

pub(crate) fn block_entity(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    block_entity_data(
        c.hop,
        c.session,
        target::BLOCK_ENTITY_DATA,
        body::saved,
        frame.body,
        &mut c.out,
    )
}
