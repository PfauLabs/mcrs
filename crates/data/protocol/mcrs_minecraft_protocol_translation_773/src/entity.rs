use mcrs_minecraft_entity_type_key::entity_type_keys::{
    ENTITY_TYPE_773, ENTITY_TYPE_774, EntityType,
};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_774;
use mcrs_minecraft_protocol::{Decode, VarInt, VarLong};
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::{
    BABY, BEE_ANGER_END_774, WOLF_ANGER_END_774,
};
use mcrs_minecraft_protocol_field::{ENTITY_DATA_773, ENTITY_DATA_774, EntityDataKind, IdValue};
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks};
use mcrs_minecraft_protocol_translation_rules::{
    add_entity, entity_type, entity_value, map_particle,
};

use crate::saved::HOVERS;
use crate::stack;
use crate::state::{Anger, State};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_774, DataComponentType,
};

const KINETIC_HIT: u8 = 2;

struct AngerIndex {
    kind: EntityType,
    index: u8,
}

const ANGER: [AngerIndex; 2] = [
    AngerIndex {
        kind: EntityType::Bee,
        index: BEE_ANGER_END_774,
    },
    AngerIndex {
        kind: EntityType::Wolf,
        index: WOLF_ANGER_END_774,
    },
];

const SQUID_SUBSTITUTES: [EntityType; 2] = [EntityType::Nautilus, EntityType::ZombieNautilus];

pub(crate) fn add_entity_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    add_entity(
        &c.hop.down,
        &mut c.session.edits,
        target::ADD_ENTITY,
        ENTITY_TYPE_774
            .id(EntityType::FallingBlock)
            .ok_or(TranslateError::Internal)?,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn remove_entities(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    for _ in 0..count {
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        c.state.angers.retain(|anger| anger.entity != entity);
    }
    Ok(Handled::Pass)
}

pub(crate) fn entity_event(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    i32::decode(&mut input).map_err(|_| MALFORMED)?;
    if u8::decode(&mut input).map_err(|_| MALFORMED)? != KINETIC_HIT {
        return Ok(Handled::Pass);
    }
    c.session.count_drop();
    Ok(Handled::Done)
}

pub(crate) fn set_time(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (session, state, out, body) = (&mut *c.session, &mut *c.state, &mut c.out, frame.body);
    let mut input = body;
    state.game_time = i64::decode(&mut input).map_err(|_| MALFORMED)?;
    let game_time = state.game_time;
    if !state.angers.iter().any(|anger| anger.end <= game_time) {
        return Ok(Handled::Pass);
    }
    let mut written = Ok(());
    state.angers.retain(|anger| {
        if anger.end > game_time || written.is_err() {
            return true;
        }
        written = out.edit(&mut session.edits, target::SET_ENTITY_DATA, &[], |e| {
            let here = e.here();
            let int = ENTITY_DATA_773
                .id(EntityDataKind::VarInt)
                .ok_or(TranslateError::Internal)?;
            e.insert(
                &here,
                &(
                    (VarInt(anger.entity), anger.index),
                    (VarInt(int), VarInt(0), METADATA_END),
                ),
            )
        });
        false
    });
    written?;
    out.copy(target::SET_TIME, body)?;
    Ok(Handled::Done)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Kept,
    Removed,
}

fn kept_index(kind: Option<EntityType>, index: u8) -> bool {
    match kind {
        Some(kind) if SQUID_SUBSTITUTES.contains(&kind) => index <= BABY,
        _ => true,
    }
}

fn anger_index(kind: Option<EntityType>, index: u8) -> bool {
    kind.is_some_and(|kind| {
        ANGER
            .iter()
            .any(|row| row.kind == kind && row.index == index)
    })
}

fn written_serializer(serializer: i32) -> Option<i32> {
    match ENTITY_DATA_774.kind(serializer)? {
        EntityDataKind::HumanoidArm => ENTITY_DATA_773.id(EntityDataKind::Byte),
        kind => ENTITY_DATA_773.id(kind),
    }
}

fn remaining(end: i64, game_time: i64) -> i32 {
    if end <= 0 {
        return 0;
    }
    let left = end.saturating_sub(game_time).clamp(0, i64::from(i32::MAX));
    i32::try_from(left).unwrap_or(i32::MAX)
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, state, out, body) = (
        c.hop,
        &mut *c.session,
        &mut *c.state,
        &mut c.out,
        frame.body,
    );
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = entity_type(session, entity)?;
    let game_time = state.game_time;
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
                if index == METADATA_END {
                    return Ok(None);
                }
                if kind.is_none() && index >= BABY {
                    untyped_high = true;
                    return Ok(None);
                }
                seen = seen.saturating_add(1);
                let serializer_field = e.read::<VarInt>()?;
                let source = serializer_field.value().0;
                let source_kind = ENTITY_DATA_774.kind(source).ok_or(MALFORMED)?;
                let written = written_serializer(source);
                if let Some(written) = written
                    && written != source
                {
                    e.replace(&serializer_field, &VarInt(written))?;
                }
                if anger_index(kind, index) && source_kind == EntityDataKind::VarLong {
                    let int = ENTITY_DATA_773
                        .id(EntityDataKind::VarInt)
                        .ok_or(TranslateError::Internal)?;
                    e.replace(&serializer_field, &VarInt(int))?;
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
                if source_kind == EntityDataKind::HumanoidArm {
                    let arm = e.read::<VarInt>()?;
                    let arm_id = u8::try_from(arm.value().0).map_err(|_| MALFORMED)?;
                    e.replace(&arm, &arm_id)?;
                    return Ok(Some(Entry::Kept));
                }
                let value_lost = mapped_value(&mut stacks, e, source)?;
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
    stacks.count(lost);
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
        return Ok(Handled::Done);
    }
    session.count_degraded(degraded);
    for anger in angers.into_iter().flatten() {
        state
            .angers
            .retain(|kept| (kept.entity, kept.index) != (anger.entity, anger.index));
        if anger.end > 0 {
            state.angers.push(anger);
        }
    }
    Ok(Handled::Done)
}

fn mapped_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    entity_value(
        e,
        &ENTITY_DATA_774,
        serializer,
        &HOVERS,
        |e, value| match value {
            IdValue::Stack => stack::down(stacks, e),
            IdValue::Profile => {
                let mut rest = e.rest();
                let profile = DATA_COMPONENT_TYPE_774
                    .id_u16(DataComponentType::Profile)
                    .ok_or(MALFORMED)?;
                SHAPES_774
                    .check(ComponentType(profile), &mut rest, 0)
                    .map_err(|_| MALFORMED)?;
                e.read_to(rest).map(drop)
            }
            IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
            IdValue::OptionalBlockState => e.map_optional_block_state(&down.block_state),
            IdValue::Particle => map_particle(stacks, e, stack::down),
        },
    )
}

fn record(angers: &mut [Option<Anger>], anger: Anger) {
    if let Some(slot) = angers.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(anger);
    }
}

const HORSE_FAMILY: [EntityType; 8] = [
    EntityType::Horse,
    EntityType::Donkey,
    EntityType::Mule,
    EntityType::Llama,
    EntityType::TraderLlama,
    EntityType::SkeletonHorse,
    EntityType::ZombieHorse,
    EntityType::Camel,
];

pub(crate) fn open_screen(c: &mut Ctx<'_, State>, _: Frame<'_>) -> Result<Handled, TranslateError> {
    c.state.hidden_mount_screen = None;
    Ok(Handled::Pass)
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
    let mount = entity_type(c.session, entity)?
        .and_then(|key| ENTITY_TYPE_774.id(key))
        .and_then(|kind| c.hop.down.entity_type.get(kind))
        .and_then(|kind| ENTITY_TYPE_773.key(kind));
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
