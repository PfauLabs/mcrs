use mcrs_minecraft_protocol_serverbound::packet_ids::v772 as serverbound_v772;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, container_click};

pub(crate) fn container_click_packet(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click(
        &c.hop.up,
        &mut c.session.edits,
        serverbound_v772::play_serverbound::CONTAINER_CLICK,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}
