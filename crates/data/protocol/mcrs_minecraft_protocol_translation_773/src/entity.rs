use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_774;
use mcrs_minecraft_protocol::{Decode, VarInt, VarLong};
use mcrs_minecraft_protocol_translation_774::serializer as newer_serializer;
use mcrs_minecraft_protocol_translation_775::{add_entity, entity_type};
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_776::{IdValue, entity_value};
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Anger, Editor, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError,
};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::registry_ids::v774::data_component_type::PROFILE;
use crate::registry_ids::v774::entity_type as newer;
use crate::stack;

const ENTITY_DATA_END: u8 = 0xFF;
const MOB_INDICES: u8 = 16;
const KINETIC_HIT: u8 = 2;
const INT: i32 = 1;
const LONG: i32 = 2;
const NO_FORM: i32 = 28;
const SHIFTED: core::ops::RangeInclusive<i32> = 29..=37;
const HUMANOID_ARM: i32 = 38;
const BYTE: i32 = 0;
const NEWER_SERIALIZERS: core::ops::RangeInclusive<i32> = 0..=42;

struct AngerIndex {
    kind: u32,
    index: u8,
}

const ANGER: [AngerIndex; 2] = [
    AngerIndex {
        kind: newer::BEE,
        index: 18,
    },
    AngerIndex {
        kind: newer::WOLF,
        index: 21,
    },
];

const SQUID_SUBSTITUTES: [u32; 2] = [newer::NAUTILUS, newer::ZOMBIE_NAUTILUS];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    match id {
        source::ADD_ENTITY => add_entity(
            &hop.down,
            &mut session.edits,
            target::ADD_ENTITY,
            newer::FALLING_BLOCK,
            body,
            out,
        )
        .map(|()| true),
        source::SET_ENTITY_DATA => entity_data(hop, session, body, out).map(|()| true),
        source::REMOVE_ENTITIES => {
            let mut input = body;
            let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            for _ in 0..count {
                let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
                session.angers.retain(|anger| anger.entity != entity);
            }
            Ok(false)
        }
        source::SET_TIME => set_time(session, body, out),
        source::ENTITY_EVENT => {
            let mut input = body;
            i32::decode(&mut input).map_err(|_| MALFORMED)?;
            if u8::decode(&mut input).map_err(|_| MALFORMED)? != KINETIC_HIT {
                return Ok(false);
            }
            session.count_drop();
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn set_time(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    session.game_time = i64::decode(&mut input).map_err(|_| MALFORMED)?;
    let game_time = session.game_time;
    if !session.angers.iter().any(|anger| anger.end <= game_time) {
        return Ok(false);
    }
    let mut written = Ok(());
    session.angers.retain(|anger| {
        if anger.end > game_time || written.is_err() {
            return true;
        }
        written = out.edit(&mut session.edits, target::SET_ENTITY_DATA, &[], |e| {
            let here = e.here();
            e.insert(
                &here,
                &(
                    (VarInt(anger.entity), anger.index),
                    (VarInt(INT), VarInt(0), ENTITY_DATA_END),
                ),
            )
        });
        false
    });
    written?;
    out.copy(target::SET_TIME, body)?;
    Ok(true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Kept,
    Removed,
}

fn kept_index(kind: Option<u32>, index: u8) -> bool {
    match kind {
        Some(kind) if SQUID_SUBSTITUTES.contains(&kind) => index <= MOB_INDICES,
        _ => true,
    }
}

fn anger_index(kind: Option<u32>, index: u8) -> bool {
    kind.is_some_and(|kind| {
        ANGER
            .iter()
            .any(|row| row.kind == kind && row.index == index)
    })
}

fn source_serializer(serializer: i32) -> Option<i32> {
    NEWER_SERIALIZERS
        .clone()
        .find(|newer| newer_serializer(*newer) == Some(serializer))
}

fn written_serializer(serializer: i32) -> Option<i32> {
    match serializer {
        NO_FORM => None,
        HUMANOID_ARM => Some(BYTE),
        serializer if SHIFTED.contains(&serializer) => Some(serializer.saturating_sub(1)),
        serializer => Some(serializer),
    }
}

fn remaining(end: i64, game_time: i64) -> i32 {
    if end <= 0 {
        return 0;
    }
    let left = end.saturating_sub(game_time).clamp(0, i64::from(i32::MAX));
    i32::try_from(left).unwrap_or(i32::MAX)
}

fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = entity_type(hop, session, entity, newer::PLAYER)?;
    let game_time = session.game_time;
    let mut degraded = 0u64;
    let mut untyped_high = false;
    let mut angers = [None::<Anger>; 2];
    let mut stacks = Stacks::new(
        &hop.down,
        &session.writer_facts.get().holder_ids,
        &mut degraded,
    );
    let start = out.buf.len();
    let mut seen = 0usize;
    let mut kept = 0usize;
    let mut lost = 0u64;
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        loop {
            let entry = e.span(|e| {
                let index = *e.read::<u8>()?.value();
                if index == ENTITY_DATA_END {
                    return Ok(None);
                }
                if kind.is_none() && index >= MOB_INDICES {
                    untyped_high = true;
                    return Ok(None);
                }
                seen = seen.saturating_add(1);
                let serializer_field = e.read::<VarInt>()?;
                let source = serializer_field.value().0;
                let written = written_serializer(source);
                if let Some(written) = written
                    && written != source
                {
                    e.replace(&serializer_field, &VarInt(written))?;
                }
                if anger_index(kind, index) && source == LONG {
                    e.replace(&serializer_field, &VarInt(INT))?;
                    let end = e.read::<VarLong>()?;
                    let left = remaining(end.value().0, game_time);
                    e.replace(&end, &VarInt(left))?;
                    record(
                        &mut angers,
                        Anger {
                            entity,
                            index,
                            end: if left > 0 { end.value().0 } else { 0 },
                        },
                    );
                    return Ok(Some(Entry::Kept));
                }
                if source == HUMANOID_ARM {
                    let arm = e.read::<VarInt>()?;
                    let arm_id = u8::try_from(arm.value().0).map_err(|_| MALFORMED)?;
                    e.replace(&arm, &arm_id)?;
                    return Ok(Some(Entry::Kept));
                }
                let newer_id = source_serializer(source).ok_or(MALFORMED)?;
                let value_lost = mapped_value(&mut stacks, e, newer_id)?;
                lost = lost.saturating_add(value_lost);
                if !kept_index(kind, index) {
                    return Ok(Some(Entry::Removed));
                }
                if written.is_none() {
                    lost = lost.saturating_add(1);
                    return Ok(Some(Entry::Removed));
                }
                Ok(Some(Entry::Kept))
            })?;
            match *entry.value() {
                None => return Ok(()),
                Some(Entry::Removed) => e.remove(&entry)?,
                Some(Entry::Kept) => kept = kept.saturating_add(1),
            }
        }
    })?;
    stacks.count_drops(lost);
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
        return Ok(());
    }
    session.count_degraded(degraded);
    for anger in angers.into_iter().flatten() {
        session
            .angers
            .retain(|kept| (kept.entity, kept.index) != (anger.entity, anger.index));
        if anger.end > 0 {
            session.angers.push(anger);
        }
    }
    Ok(())
}

fn mapped_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    entity_value(e, serializer, &HOVERS, |e, value| match value {
        IdValue::Stack => stack::down(stacks, e),
        IdValue::Profile => {
            let mut rest = e.rest();
            SHAPES_774
                .check(ComponentType(PROFILE), &mut rest, 0)
                .map_err(|_| MALFORMED)?;
            e.read_to(rest).map(drop)
        }
        IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
        IdValue::OptionalBlockState => optional_block_state(&down.block_state, e),
        IdValue::Particle => particle(stacks, e),
    })
}

fn optional_block_state(states: &Remap, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let source = e.read::<VarInt>()?;
    let state = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
    let mapped = if state == 0 { 0 } else { states.wire(state)? };
    if mapped != source.value().0 {
        e.replace(&source, &VarInt(mapped))?;
    }
    Ok(())
}

fn record(angers: &mut [Option<Anger>], anger: Anger) {
    if let Some(slot) = angers.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(anger);
    }
}
