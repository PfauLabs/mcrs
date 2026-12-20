use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::{
    CUBE_REMOVED_776, CUBE_SIZE_775, CUBE_SIZE_776,
};
use mcrs_minecraft_protocol_field::{ENTITY_DATA_776, IdValue};
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};
use mcrs_minecraft_protocol_translation_rules::{entity_type, entity_value};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::stack;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_776, DataComponentType,
};

const CUBE_MOBS: [EntityType; 3] = [
    EntityType::Slime,
    EntityType::MagmaCube,
    EntityType::SulfurCube,
];
const TNT_MINECART_FUSE: u8 = 70;
const MINECART_FUSE: u8 = 10;

pub(crate) fn entity_data(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out, body) = (c.hop, &mut *c.session, &mut c.out, frame.body);
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = entity_type(session, entity)?;
    let cube = kind.is_some_and(|kind| CUBE_MOBS.contains(&kind));
    let mut degraded = 0u64;
    let mut untyped_high = false;
    let mut stacks = Stacks::new(
        &hop.down,
        &session.writer_facts.get().holder_ids,
        &mut degraded,
    );
    let down = stacks.remaps();
    let start = out.buf.len();
    let mut seen = 0usize;
    let mut kept = 0usize;
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        loop {
            let entry =
                e.span(|e| {
                    let index_field = e.read::<u8>()?;
                    let index = *index_field.value();
                    if index == METADATA_END {
                        return Ok(None);
                    }
                    if kind.is_none() && index >= CUBE_SIZE_775 {
                        untyped_high = true;
                        return Ok(None);
                    }
                    seen = seen.saturating_add(1);
                    if cube && index == CUBE_SIZE_776 {
                        e.replace(&index_field, &CUBE_SIZE_775)?;
                    }
                    let serializer = e.read::<VarInt>()?.value().0;
                    let lost =
                        entity_value(e, &ENTITY_DATA_776, serializer, &HOVERS, |e, value| {
                            match value {
                                IdValue::Stack => stack::down(&mut stacks, e),
                                IdValue::Profile => {
                                    let mut rest = e.rest();
                                    let profile = DATA_COMPONENT_TYPE_776
                                        .id_u16(DataComponentType::Profile)
                                        .ok_or(MALFORMED)?;
                                    SHAPES_776
                                        .check(ComponentType(profile), &mut rest, 0)
                                        .map_err(|_| MALFORMED)?;
                                    e.read_to(rest).map(drop)
                                }
                                IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
                                IdValue::OptionalBlockState => {
                                    e.map_optional_block_state(&down.block_state)
                                }
                                IdValue::Particle => particle(&mut stacks, e),
                            }
                        })?;
                    stacks.count(lost);
                    Ok(Some(index))
                })?;
            let Some(index) = *entry.value() else {
                return Ok(());
            };
            if cube && CUBE_REMOVED_776.contains(&index) {
                e.remove(&entry)?;
            } else {
                kept = kept.saturating_add(1);
            }
        }
    })?;
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(degraded);
    }
    Ok(Handled::Done)
}

pub(crate) fn entity_event(
    ctx: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (session, out, body) = (&mut *ctx.session, &mut ctx.out, frame.body);
    let [a, b, c, d, event] = body else {
        return Err(MALFORMED);
    };
    if *event != TNT_MINECART_FUSE {
        return Ok(Handled::Pass);
    }
    match entity_type(session, i32::from_be_bytes([*a, *b, *c, *d]))? {
        None => session.count_drop(),
        Some(EntityType::TntMinecart) => {
            out.edit(&mut session.edits, target::ENTITY_EVENT, body, |e| {
                e.bytes(4)?;
                let event = e.read::<u8>()?;
                e.replace(&event, &MINECART_FUSE)
            })?;
        }
        Some(_) => return Ok(Handled::Pass),
    }
    Ok(Handled::Done)
}
