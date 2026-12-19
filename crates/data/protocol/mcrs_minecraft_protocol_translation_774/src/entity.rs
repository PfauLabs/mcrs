use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_775;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_775::entity_type;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_776::{IdValue, entity_value};
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    HopContext, MALFORMED, Records, SessionState, TranslateError,
};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::registry_ids::v775::data_component_type::PROFILE;
use crate::registry_ids::v775::entity_type as newer;
use crate::stack;

const ENTITY_DATA_END: u8 = 0xFF;
const AGE_LOCKED: u8 = 17;

const AGEABLE: [u32; 39] = [
    newer::ARMADILLO,
    newer::AXOLOTL,
    newer::BEE,
    newer::CAMEL,
    newer::CAMEL_HUSK,
    newer::CAT,
    newer::CHICKEN,
    newer::COW,
    newer::DOLPHIN,
    newer::DONKEY,
    newer::FOX,
    newer::FROG,
    newer::GLOW_SQUID,
    newer::GOAT,
    newer::HAPPY_GHAST,
    newer::HOGLIN,
    newer::HORSE,
    newer::LLAMA,
    newer::MOOSHROOM,
    newer::MULE,
    newer::NAUTILUS,
    newer::OCELOT,
    newer::PANDA,
    newer::PARROT,
    newer::PIG,
    newer::POLAR_BEAR,
    newer::RABBIT,
    newer::SHEEP,
    newer::SKELETON_HORSE,
    newer::SNIFFER,
    newer::SQUID,
    newer::STRIDER,
    newer::TRADER_LLAMA,
    newer::TURTLE,
    newer::VILLAGER,
    newer::WANDERING_TRADER,
    newer::WOLF,
    newer::ZOMBIE_HORSE,
    newer::ZOMBIE_NAUTILUS,
];

struct RemovedIndex {
    kind: u32,
    index: u8,
}

const REMOVED_INDICES: [RemovedIndex; 7] = [
    RemovedIndex {
        kind: newer::TADPOLE,
        index: 17,
    },
    RemovedIndex {
        kind: newer::CAT,
        index: 24,
    },
    RemovedIndex {
        kind: newer::CHICKEN,
        index: 19,
    },
    RemovedIndex {
        kind: newer::COW,
        index: 19,
    },
    RemovedIndex {
        kind: newer::PIG,
        index: 20,
    },
    RemovedIndex {
        kind: newer::VILLAGER,
        index: 20,
    },
    RemovedIndex {
        kind: newer::ZOMBIE_VILLAGER,
        index: 21,
    },
];

const SOURCE_ONLY_SERIALIZERS: [i32; 4] = [22, 24, 29, 31];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Index {
    Kept(u8),
    Removed,
}

fn index(kind: u32, index: u8) -> Index {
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

#[must_use]
pub fn serializer(id: i32) -> Option<i32> {
    match id {
        0..=21 => Some(id),
        23 => Some(22),
        25..=28 => Some(id.saturating_sub(2)),
        30 => Some(27),
        32..=42 => Some(id.saturating_sub(4)),
        _ => None,
    }
}

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = entity_type(hop, session, entity, newer::PLAYER)?;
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
                if raw == ENTITY_DATA_END {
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
                let written = serializer(source);
                if let Some(written) = written
                    && written != source
                {
                    e.replace(&serializer_field, &VarInt(written))?;
                }
                let value_lost = entity_value(e, source, &HOVERS, |e, value| match value {
                    IdValue::Stack => stack::down(&mut stacks, e),
                    IdValue::Profile => {
                        let mut rest = e.rest();
                        SHAPES_775
                            .check(ComponentType(PROFILE), &mut rest, 0)
                            .map_err(|_| MALFORMED)?;
                        e.read_to(rest).map(drop)
                    }
                    IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
                    IdValue::OptionalBlockState => {
                        let source = e.read::<VarInt>()?;
                        let state = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
                        let mapped = if state == 0 {
                            0
                        } else {
                            down.block_state.wire(state)?
                        };
                        if mapped != source.value().0 {
                            e.replace(&source, &VarInt(mapped))?;
                        }
                        Ok(())
                    }
                    IdValue::Particle => particle(&mut stacks, e),
                })?;
                lost = lost.saturating_add(value_lost);
                let unknown = written.is_none() || SOURCE_ONLY_SERIALIZERS.contains(&source);
                if unknown && mapped != Index::Removed {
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
    stacks.count_drops(lost);
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(degraded);
    }
    Ok(())
}
