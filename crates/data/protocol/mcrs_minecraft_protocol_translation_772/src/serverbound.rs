use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::ids::{v772, v773};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, MALFORMED, Phase, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::container_click;

use crate::configuration::{ACCEPT, DECLINE};
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::debug_subscription::DEDICATED_SERVER_TICK_TIME;

const ONE: VarInt = VarInt(1);

pub(crate) fn up(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    match (phase, frame.id) {
        (Phase::Configuration, v772::configuration_serverbound::CUSTOM_CLICK_ACTION) => {
            click(frame.body, out)
        }
        (Phase::Game, v772::play_serverbound::DEBUG_SAMPLE_SUBSCRIPTION) => {
            let tick_time = VarInt(DEDICATED_SERVER_TICK_TIME.cast_signed());
            out.edit(
                &mut session.edits,
                v773::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
                &[],
                |e| {
                    let here = e.here();
                    e.insert(&here, &(ONE, tick_time))
                },
            )?;
            Ok(true)
        }
        (Phase::Game, v772::play_serverbound::CONTAINER_CLICK) => container_click(
            &hop.up,
            &mut session.edits,
            v773::play_serverbound::CONTAINER_CLICK,
            frame.body,
            out,
        )
        .map(|()| true),
        _ => Ok(false),
    }
}

fn click(body: &[u8], out: &mut Records<'_>) -> Result<bool, TranslateError> {
    let mut input = body;
    let id = <&str>::decode(&mut input).map_err(|_| MALFORMED)?;
    match id {
        ACCEPT => {
            out.copy(v773::configuration_serverbound::ACCEPT_CODE_OF_CONDUCT, &[])?;
            Ok(true)
        }
        DECLINE => Err(MALFORMED),
        _ => Ok(false),
    }
}
