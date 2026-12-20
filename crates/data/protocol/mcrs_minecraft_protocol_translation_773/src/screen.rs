use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, TextPacket, entity_type};

use crate::saved::HOVERS;
use crate::state::State;

use mcrs_minecraft_protocol_translation_core::registry_ids::v773::entity_type as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v774::entity_type as newer;

const HORSE_FAMILY: [u32; 8] = [
    older::HORSE,
    older::DONKEY,
    older::MULE,
    older::LLAMA,
    older::TRADER_LLAMA,
    older::SKELETON_HORSE,
    older::ZOMBIE_HORSE,
    older::CAMEL,
];

pub(crate) fn open_screen(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.state.hidden_mount_screen = None;
    let session = &mut *c.session;
    let Some(degraded) = HOVERS.rewrite(
        &mut c.out,
        &mut session.edits,
        target::OPEN_SCREEN,
        TextPacket::OpenScreen,
        frame.body,
    )?
    else {
        return Ok(Handled::Pass);
    };
    session.count_degraded(degraded);
    Ok(Handled::Done)
}

pub(crate) fn mount_screen_open(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.state.hidden_mount_screen = None;
    let mut input = frame.body;
    let container = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    let entity = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    let mount = entity_type(c.hop, c.session, entity, newer::PLAYER)?
        .and_then(|kind| c.hop.down.entity_type.get(kind));
    if mount.is_none_or(|mount| HORSE_FAMILY.contains(&mount)) {
        c.out.copy(target::HORSE_SCREEN_OPEN, frame.body)?;
        return Ok(Handled::Done);
    }
    c.state.hidden_mount_screen = Some(container);
    c.session.count_drop();
    Ok(Handled::Done)
}

pub(crate) fn container(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let container = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    if c.state.hidden_mount_screen != Some(container) {
        return Ok(Handled::Pass);
    }
    if frame.id == source::CONTAINER_CLOSE {
        c.state.hidden_mount_screen = None;
    }
    c.session.count_drop();
    Ok(Handled::Done)
}
