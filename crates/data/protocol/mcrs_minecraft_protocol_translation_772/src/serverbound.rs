use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_serverbound::packet_ids::v773 as serverbound_v773;
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::debug_subscription::DEDICATED_SERVER_TICK_TIME;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, container_click};

use crate::configuration::{ACCEPT, DECLINE};
use crate::state::State;

const ONE: VarInt = VarInt(1);

pub(crate) fn debug_sample(
    c: &mut Ctx<'_, State>,
    _frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let tick_time = VarInt(DEDICATED_SERVER_TICK_TIME.cast_signed());
    c.out.edit(
        &mut c.session.edits,
        serverbound_v773::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &(ONE, tick_time))
        },
    )?;
    Ok(Handled::Done)
}

pub(crate) fn click_container(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click(
        &c.hop.up,
        &mut c.session.edits,
        serverbound_v773::play_serverbound::CONTAINER_CLICK,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn click(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let id = <&str>::decode(&mut input).map_err(|_| MALFORMED)?;
    match id {
        ACCEPT => {
            c.out.copy(
                serverbound_v773::configuration_serverbound::ACCEPT_CODE_OF_CONDUCT,
                &[],
            )?;
            Ok(Handled::Done)
        }
        DECLINE => Err(MALFORMED),
        _ => Ok(Handled::Pass),
    }
}
