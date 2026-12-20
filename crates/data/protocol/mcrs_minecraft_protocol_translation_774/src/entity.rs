use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_775;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::AGE_LOCKED;
use mcrs_minecraft_protocol_field::{ENTITY_DATA_774, ENTITY_DATA_775, IdValue};
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};
use mcrs_minecraft_protocol_translation_rules::{entity_type, entity_value, map_particle};

use crate::body::HOVERS;
use crate::stack;
use crate::state::State;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_775, DataComponentType,
};

const AGEABLE: [EntityType; 39] = [
    EntityType::Armadillo,
    EntityType::Axolotl,
    EntityType::Bee,
    EntityType::Camel,
    EntityType::CamelHusk,
    EntityType::Cat,
    EntityType::Chicken,
    EntityType::Cow,
    EntityType::Dolphin,
    EntityType::Donkey,
    EntityType::Fox,
    EntityType::Frog,
    EntityType::GlowSquid,
    EntityType::Goat,
    EntityType::HappyGhast,
    EntityType::Hoglin,
    EntityType::Horse,
    EntityType::Llama,
    EntityType::Mooshroom,
    EntityType::Mule,
    EntityType::Nautilus,
    EntityType::Ocelot,
    EntityType::Panda,
    EntityType::Parrot,
    EntityType::Pig,
    EntityType::PolarBear,
    EntityType::Rabbit,
    EntityType::Sheep,
    EntityType::SkeletonHorse,
    EntityType::Sniffer,
    EntityType::Squid,
    EntityType::Strider,
    EntityType::TraderLlama,
    EntityType::Turtle,
    EntityType::Villager,
    EntityType::WanderingTrader,
    EntityType::Wolf,
    EntityType::ZombieHorse,
    EntityType::ZombieNautilus,
];

struct RemovedIndex {
    kind: EntityType,
    index: u8,
}

const REMOVED_INDICES: [RemovedIndex; 7] = [
    RemovedIndex {
        kind: EntityType::Tadpole,
        index: 17,
    },
    RemovedIndex {
        kind: EntityType::Cat,
        index: 24,
    },
    RemovedIndex {
        kind: EntityType::Chicken,
        index: 19,
    },
    RemovedIndex {
        kind: EntityType::Cow,
        index: 19,
    },
    RemovedIndex {
        kind: EntityType::Pig,
        index: 20,
    },
    RemovedIndex {
        kind: EntityType::Villager,
        index: 20,
    },
    RemovedIndex {
        kind: EntityType::ZombieVillager,
        index: 21,
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Index {
    Kept(u8),
    Removed,
}

fn index(kind: EntityType, index: u8) -> Index {
    let removed = (AGEABLE.contains(&kind) && index == AGE_LOCKED)
        || REMOVED_INDICES
            .iter()
            .any(|row| row.kind == kind && row.index == index);
    if removed {
        return Index::Removed;
    }
    if AGEABLE.contains(&kind) && index > AGE_LOCKED {
        return Index::Kept(index.saturating_sub(1));
    }
    Index::Kept(index)
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out, body) = (c.hop, &mut *c.session, &mut c.out, frame.body);
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = entity_type(session, entity)?;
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
    let mut lost = 0u64;
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        loop {
            let entry = e.span(|e| {
                let index_field = e.read::<u8>()?;
                let raw = *index_field.value();
                if raw == METADATA_END {
                    return Ok(None);
                }
                let mapped = match kind {
                    Some(kind) => index(kind, raw),
                    None if raw >= AGE_LOCKED => {
                        untyped_high = true;
                        return Ok(None);
                    }
                    None => Index::Kept(raw),
                };
                seen = seen.saturating_add(1);
                if let Index::Kept(mapped) = mapped
                    && mapped != raw
                {
                    e.replace(&index_field, &mapped)?;
                }
                let serializer_field = e.read::<VarInt>()?;
                let source = serializer_field.value().0;
                let written = ENTITY_DATA_775.convert(source, &ENTITY_DATA_774);
                if let Some(written) = written
                    && written != source
                {
                    e.replace(&serializer_field, &VarInt(written))?;
                }
                let value_lost =
                    entity_value(
                        e,
                        &ENTITY_DATA_775,
                        source,
                        &HOVERS,
                        |e, value| match value {
                            IdValue::Stack => stack::down(&mut stacks, e),
                            IdValue::Profile => {
                                let mut rest = e.rest();
                                let profile = DATA_COMPONENT_TYPE_775
                                    .id_u16(DataComponentType::Profile)
                                    .ok_or(MALFORMED)?;
                                SHAPES_775
                                    .check(ComponentType(profile), &mut rest, 0)
                                    .map_err(|_| MALFORMED)?;
                                e.read_to(rest).map(drop)
                            }
                            IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
                            IdValue::OptionalBlockState => {
                                e.map_optional_block_state(&down.block_state)
                            }
                            IdValue::Particle => map_particle(&mut stacks, e, stack::template_down),
                        },
                    )?;
                lost = lost.saturating_add(value_lost);
                if written.is_none() && mapped != Index::Removed {
                    lost = lost.saturating_add(1);
                    return Ok(Some(Index::Removed));
                }
                Ok(Some(mapped))
            })?;
            match *entry.value() {
                None => return Ok(()),
                Some(Index::Removed) => e.remove(&entry)?,
                Some(Index::Kept(_)) => kept = kept.saturating_add(1),
            }
        }
    })?;
    stacks.count(lost);
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(degraded);
    }
    Ok(Handled::Done)
}
