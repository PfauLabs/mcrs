use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_field::entity_data_index::{
    CUBE_REMOVED_776, CUBE_SIZE_775, CUBE_SIZE_776,
};
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEntry, DataPacket, Handled, Walks, entity_ref, entity_type, map_entity_data,
    map_entity_value,
};

use crate::body::NBT_RULES;
use crate::particle::particle;
use crate::stack;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

const CUBE_MOBS: [EntityType; 3] = [
    EntityType::Slime,
    EntityType::MagmaCube,
    EntityType::SulfurCube,
];
const TNT_MINECART_FUSE: u8 = 70;
const MINECART_FUSE: u8 = 10;

pub(crate) fn data_index(kind: EntityType, index: u8) -> Option<u8> {
    match index {
        _ if !CUBE_MOBS.contains(&kind) => Some(index),
        CUBE_SIZE_776 => Some(CUBE_SIZE_775),
        _ => (!CUBE_REMOVED_776.contains(&index)).then_some(index),
    }
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out, body) = (c.hop, &mut *c.session, &mut c.out, frame.body);
    let kind = entity_ref(hop, session, body)?.kind;
    let cube = kind.is_some_and(|kind| CUBE_MOBS.contains(&kind));
    let packet = DataPacket {
        target: target::SET_ENTITY_DATA,
        body,
        untyped_from: kind.is_none().then_some(CUBE_SIZE_775),
    };
    map_entity_data(hop, session, out, packet, |stacks, e, field| {
        let index = *field.value();
        if cube && index == CUBE_SIZE_776 {
            e.replace(field, &CUBE_SIZE_775)?;
        }
        let serializer = e.read::<VarInt>()?.value().0;
        let lost = map_entity_value(
            stacks,
            e,
            serializer,
            &NBT_RULES,
            Walks {
                stack: stack::down,
                particle,
            },
        )?;
        stacks.count(lost);
        if cube && CUBE_REMOVED_776.contains(&index) {
            Ok(DataEntry::Removed)
        } else {
            Ok(DataEntry::Kept)
        }
    })?;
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
    match entity_type(ctx.hop, session, i32::from_be_bytes([*a, *b, *c, *d]))? {
        None => session.count_drop(),
        Some(EntityType::TntMinecart) => {
            out.edit(target::ENTITY_EVENT, body, |e| {
                e.bytes(4)?;
                let event = e.read::<u8>()?;
                e.replace(&event, &MINECART_FUSE)
            })?;
        }
        Some(_) => return Ok(Handled::Pass),
    }
    Ok(Handled::Done)
}
