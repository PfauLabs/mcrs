use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;
use mcrs_minecraft_protocol_serverbound::packet_ids::v772 as serverbound_v772;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, container_click};

const MAX_KNOWN_PACKS: usize = 64;

pub(crate) fn no_known_packs(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (session, out) = (&mut *c.session, &mut c.out);
    let mut input = frame.body;
    let answer = ServerboundSelectKnownPacks::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() || answer.known_packs.len() > MAX_KNOWN_PACKS {
        return Err(MALFORMED);
    }
    out.edit(
        &mut session.edits,
        serverbound_v772::configuration_serverbound::SELECT_KNOWN_PACKS,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &VarInt(0))
        },
    )?;
    session.count_pruned(u64::try_from(answer.known_packs.len()).unwrap_or(u64::MAX));
    Ok(Handled::Done)
}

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
