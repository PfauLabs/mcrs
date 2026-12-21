use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_field::entity_data_index::AGE_LOCKED;
use mcrs_minecraft_protocol_translation_core::{Frame, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEntry, DataPacket, Handled, OptionsLoss, Walks, entity_ref, map_entity_data,
    map_entity_value, map_particle,
};

use crate::body::HOVERS;
use crate::stack;
use crate::state::State;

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
    let kind = entity_ref(session, body)?.kind;
    let packet = DataPacket {
        target: target::SET_ENTITY_DATA,
        body,
        untyped_from: kind.is_none().then_some(AGE_LOCKED),
    };
    map_entity_data(hop, session, out, packet, |stacks, e, field| {
        let raw = *field.value();
        let mapped = kind.map_or(Index::Kept(raw), |kind| index(kind, raw));
        if let Index::Kept(mapped) = mapped
            && mapped != raw
        {
            e.replace(field, &mapped)?;
        }
        let serializer_field = e.read::<VarInt>()?;
        let source = serializer_field.value().0;
        let written = stacks
            .remaps()
            .from
            .entity_data
            .convert(source, &stacks.remaps().to.entity_data);
        if let Some(written) = written
            && written != source
        {
            e.replace(&serializer_field, &VarInt(written))?;
        }
        let lost = map_entity_value(
            stacks,
            e,
            source,
            &HOVERS,
            Walks {
                stack: stack::down,
                particle: |stacks, e| {
                    map_particle(stacks, e, stack::template_down, OptionsLoss::Counted)
                },
            },
        )?;
        stacks.count(lost);
        if written.is_none() && mapped != Index::Removed {
            stacks.count(1);
            return Ok(DataEntry::Removed);
        }
        Ok(match mapped {
            Index::Removed => DataEntry::Removed,
            Index::Kept(_) => DataEntry::Kept,
        })
    })?;
    Ok(Handled::Done)
}
