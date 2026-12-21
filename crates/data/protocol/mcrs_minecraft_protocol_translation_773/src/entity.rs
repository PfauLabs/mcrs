use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{Decode, VarInt, VarLong};
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_field::EntityDataKind;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::{
    BABY, BEE_ANGER_END_774, WOLF_ANGER_END_774,
};
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, Remaps, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEnd, DataEntry, DataPacket, EntityRef, Handled, OptionsLoss, Walks, add_entity,
    entity_ref, entity_type, map_entity_data, map_entity_value, map_particle,
};

use crate::saved::HOVERS;
use crate::stack;
use crate::state::{Anger, State};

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
        |_| None,
        frame.body,
        &mut c.out,
    )
    .map(|_| Handled::Done)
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
    let (down, session, state, out, body) = (
        &c.hop.down,
        &mut *c.session,
        &mut *c.state,
        &mut c.out,
        frame.body,
    );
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
            let int = down
                .to
                .entity_data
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

fn written_serializer(down: &Remaps, serializer: i32) -> Option<i32> {
    match down.from.entity_data.kind(serializer)? {
        EntityDataKind::HumanoidArm => down.to.entity_data.id(EntityDataKind::Byte),
        kind => down.to.entity_data.id(kind),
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
    let EntityRef { entity, kind } = entity_ref(session, body)?;
    let game_time = state.game_time;
    let mut angers = [None::<Anger>; 2];
    let packet = DataPacket {
        target: target::SET_ENTITY_DATA,
        body,
        untyped_from: kind.is_none().then_some(BABY),
    };
    let end = map_entity_data(hop, session, out, packet, |stacks, e, field| {
        let index = *field.value();
        let serializer_field = e.read::<VarInt>()?;
        let source = serializer_field.value().0;
        let down = stacks.remaps();
        let source_kind = down.from.entity_data.kind(source).ok_or(MALFORMED)?;
        let written = written_serializer(down, source);
        if let Some(written) = written
            && written != source
        {
            e.replace(&serializer_field, &VarInt(written))?;
        }
        if anger_index(kind, index) && source_kind == EntityDataKind::VarLong {
            let int = down
                .to
                .entity_data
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
            return Ok(DataEntry::Kept);
        }
        if source_kind == EntityDataKind::HumanoidArm {
            let arm = e.read::<VarInt>()?;
            let arm_id = u8::try_from(arm.value().0).map_err(|_| MALFORMED)?;
            e.replace(&arm, &arm_id)?;
            return Ok(DataEntry::Kept);
        }
        let lost = mapped_value(stacks, e, source)?;
        stacks.count(lost);
        if !kept_index(kind, index) {
            return Ok(DataEntry::Removed);
        }
        if written.is_none() {
            stacks.count(1);
            return Ok(DataEntry::Removed);
        }
        Ok(DataEntry::Kept)
    })?;
    if end == DataEnd::Written {
        update_angers(state, angers);
    }
    Ok(Handled::Done)
}

fn update_angers(state: &mut State, angers: [Option<Anger>; 2]) {
    for anger in angers.into_iter().flatten() {
        state
            .angers
            .retain(|kept| (kept.entity, kept.index) != (anger.entity, anger.index));
        if anger.end > 0 {
            state.angers.push(anger);
        }
    }
}

fn mapped_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
) -> Result<u64, TranslateError> {
    map_entity_value(
        stacks,
        e,
        serializer,
        &HOVERS,
        Walks {
            stack: stack::down,
            particle: |stacks, e| map_particle(stacks, e, stack::down, OptionsLoss::Counted),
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
    let (Some(newer), Some(older)) = (c.hop.down.from.entity_types, c.hop.down.to.entity_types)
    else {
        return Err(TranslateError::Internal);
    };
    let mount = entity_type(c.session, entity)?
        .and_then(|key| newer.id(key))
        .and_then(|kind| c.hop.down.entity_type.get(kind))
        .and_then(|kind| older.key(kind));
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
