use mcrs_minecraft_protocol_translation_775::container_click;
use mcrs_minecraft_protocol_translation_core::ids::{v773, v774};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError,
};

pub(crate) fn up(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if phase != Phase::Game || frame.id != v773::play_serverbound::CONTAINER_CLICK {
        return Ok(false);
    }
    container_click(
        &hop.up,
        &mut session.edits,
        v774::play_serverbound::CONTAINER_CLICK,
        frame.body,
        out,
    )
    .map(|()| true)
}
