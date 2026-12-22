use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as target_ids;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks, entity_ref, insert_packet};

use crate::entity::{
    BOOLEAN_SERIALIZER, BYTE_SERIALIZER, HORSE_FLAGS_INDEX, PIG_SADDLE_INDEX, SADDLED_BIT,
    STRIDER_SADDLE_INDEX, is_horse,
};
use crate::orbs;
use crate::stack::RULES;
use crate::state::State;

const SADDLE_SLOT: u8 = 7;
const MORE: u8 = 0x80;

#[derive(Default)]
struct Seen {
    saddle: Option<bool>,
    kept: usize,
}

pub(crate) fn set_equipment(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    orbs::release(c, None)?;
    let found = entity_ref(c.session, frame.body)?;
    let mount = found
        .kind
        .filter(|kind| matches!(kind, EntityType::Pig | EntityType::Strider) || is_horse(*kind));
    let target = c.target()?;
    let hop = c.hop;
    let start = c.out.buf.len();
    let mut seen = Seen::default();
    let mut degraded = 0;
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &hop.down,
        &session.writer_facts.get().holder_ids,
        &mut degraded,
    );
    c.out.edit(&mut session.edits, target, frame.body, |e| {
        e.read::<VarInt>()?;
        let mut last_kept = None;
        loop {
            let mut more = false;
            let entry = e.span(|e| {
                let slot_field = e.read::<u8>()?;
                let slot = *slot_field.value();
                more = slot & MORE != 0;
                let filled = e.rest().first().is_some_and(|count| *count != 0);
                RULES.down(&mut stacks, e)?;
                Ok((slot_field, slot & !MORE, filled))
            })?;
            let (slot_field, slot, filled) = entry.value();
            if *slot == SADDLE_SLOT {
                seen.saddle = Some(*filled);
                e.remove(&entry)?;
                if !more && let Some((field, slot)) = last_kept {
                    e.replace(&field, &slot)?;
                }
            } else {
                seen.kept = seen.kept.saturating_add(1);
                last_kept = Some((*slot_field, *slot));
            }
            if !more {
                return Ok(());
            }
        }
    })?;
    if seen.saddle.is_some() && seen.kept == 0 {
        c.out.buf.truncate(start);
    }
    c.session.count_degraded(degraded);
    let Some(saddled) = seen.saddle else {
        return Ok(Handled::Done);
    };
    let Some(kind) = mount else {
        if seen.kept == 0 {
            c.session.count_drop();
        } else {
            c.session.count_degraded(1);
        }
        return Ok(Handled::Done);
    };
    let held = c.state.mounts.entry(found.entity).or_default();
    held.saddled = saddled;
    let (index, serializer, value) = match kind {
        EntityType::Pig => (PIG_SADDLE_INDEX, BOOLEAN_SERIALIZER, u8::from(saddled)),
        EntityType::Strider => (STRIDER_SADDLE_INDEX, BOOLEAN_SERIALIZER, u8::from(saddled)),
        _ => (
            HORSE_FLAGS_INDEX,
            BYTE_SERIALIZER,
            if saddled {
                held.flags | SADDLED_BIT
            } else {
                held.flags & !SADDLED_BIT
            },
        ),
    };
    let emulated = &mut c.session.counters.emulated;
    *emulated = emulated.saturating_add(1);
    insert_packet(
        c,
        target_ids::SET_ENTITY_DATA,
        &(
            (VarInt(found.entity), index),
            VarInt(serializer),
            value,
            METADATA_END,
        ),
    )?;
    Ok(Handled::Done)
}
