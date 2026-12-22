use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, insert_packet, map_added_entity};

use crate::state::{HeldOrb, State};

const UUID_BYTES: usize = 16;
const DEFAULT_VALUE: i16 = 1;

pub(crate) fn release(c: &mut Ctx<'_, State>, value: Option<i32>) -> Result<(), TranslateError> {
    let Some(orb) = c.state.orb.take() else {
        return Ok(());
    };
    let value = value.map_or(DEFAULT_VALUE, |value| {
        i16::try_from(value.clamp(i32::from(DEFAULT_VALUE), i32::from(i16::MAX)))
            .unwrap_or(DEFAULT_VALUE)
    });
    let emulated = &mut c.session.counters.emulated;
    *emulated = emulated.saturating_add(1);
    insert_packet(
        c,
        target::ADD_EXPERIENCE_ORB,
        &(VarInt(orb.entity), RawBytes(&orb.position), value),
    )
}

pub(crate) fn add_entity(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release(c, None)?;
    let mut input = frame.body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    input = input.get(UUID_BYTES..).ok_or(MALFORMED)?;
    let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    let types = c
        .hop
        .down
        .from
        .entity_types
        .ok_or(TranslateError::Internal)?;
    c.state.forget(entity);
    if types.key(kind) == Some(EntityType::ExperienceOrb) {
        let position = *input.first_chunk().ok_or(MALFORMED)?;
        c.state.orb = Some(HeldOrb { entity, position });
        return Ok(Handled::Done);
    }
    let (hop, target) = (c.hop, c.target()?);
    map_added_entity(hop, c.session, &mut c.out, target, frame.body)
}

pub(crate) fn remove_entities(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release(c, None)?;
    let mut input = frame.body;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    for _ in 0..count {
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        c.state.forget(entity);
    }
    Ok(Handled::Pass)
}

pub(crate) fn entity_motion(
    c: &mut Ctx<'_, State>,
    _: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release(c, None)?;
    Ok(Handled::Pass)
}
