use alloc::string::ToString;
use alloc::vec::Vec;
use core::ops::RangeInclusive;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_773;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_layout::{
    ENTITY_DATA_775, IdValue, LEVEL_PARTICLES_HEAD_773, PARTICLES_773,
    serializer_774 as newer_serializer,
};
use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{
    entity_type, entity_value, map_level_particles, map_particle_with, particle_options,
};

use crate::profile;
use crate::saved::HOVERS;
use crate::stack;
use crate::state::NpcValue;
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::data_component_type::PROFILE;
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::entity_type as newer;
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::particle_type as newer_particle;

const UUID_BYTES: usize = 16;
const POSITION: usize = 24;
const ANGLES: usize = 3;
const ENTITY_DATA_END: u8 = 0xFF;
const FIRST_CHANGED_INDEX: u8 = 15;
const GOLEM_FIRST_REMOVED: u8 = 16;
const DISPLAY_CONTEXT: u8 = 24;
const ON_SHELF: u8 = 9;
const FIXED: u8 = 8;
const PROFILE_INDEX: u8 = 17;
const IMMOVABLE: u8 = 18;
const DESCRIPTION: u8 = 19;
const LEFT_SHOULDER: u8 = 19;
const RIGHT_SHOULDER: u8 = 20;
const BYTE: i32 = 0;
const COMPOUND: i32 = 16;
const OPTIONAL_UNSIGNED_INT: i32 = 19;
const RESOLVABLE_PROFILE: i32 = 36;
const KEPT_SERIALIZERS: RangeInclusive<i32> = 0..=15;
const SHIFTED_SERIALIZERS: RangeInclusive<i32> = 16..=31;
const VECTOR: i32 = 34;
const QUATERNION: i32 = 35;
const FIRST_SHIFTED_BY_773: i32 = 28;
const NEWER_SERIALIZERS: RangeInclusive<i32> = 0..=42;
const MAX_VELOCITY: f64 = 3.9;
const VELOCITY_SCALE: f64 = 8000.0;
const PARROT: &str = "minecraft:parrot";
const ID: &str = "id";
const VARIANT: &str = "Variant";
const ABSENT: u8 = 0;
const TRUE: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spawn {
    pub(crate) entity: i32,
    pub(crate) uuid: u128,
    pub(crate) kind: u32,
    pub(crate) position: [f64; 3],
    pub(crate) motion: LpVec3,
    pub(crate) pitch: u8,
    pub(crate) yaw: u8,
    pub(crate) head_yaw: u8,
    pub(crate) data: i32,
}

#[derive(Debug, Default)]
pub(crate) struct NpcData {
    pub(crate) properties: Option<Vec<u8>>,
    pub(crate) values: Vec<NpcValue>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Kept,
    Removed,
}

pub(crate) fn velocity(motion: LpVec3) -> [i16; 3] {
    let scaled = |value: f64| (value.clamp(-MAX_VELOCITY, MAX_VELOCITY) * VELOCITY_SCALE) as i16;
    [scaled(motion.0.x), scaled(motion.0.y), scaled(motion.0.z)]
}

pub(crate) fn spawn(body: &[u8]) -> Result<Spawn, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let uuid = u128::decode(&mut input).map_err(|_| MALFORMED)?;
    let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    let position = <[f64; 3]>::decode(&mut input).map_err(|_| MALFORMED)?;
    let motion = LpVec3::decode(&mut input).map_err(|_| MALFORMED)?;
    let [pitch, yaw, head_yaw] = <[u8; ANGLES]>::decode(&mut input).map_err(|_| MALFORMED)?;
    let data = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    Ok(Spawn {
        entity,
        uuid,
        kind,
        position,
        motion,
        pitch,
        yaw,
        head_yaw,
        data,
    })
}

pub(crate) fn add_entity(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let down = &hop.down;
    out.edit(&mut session.edits, target::ADD_ENTITY, body, |e| {
        e.read::<VarInt>()?;
        e.bytes(UUID_BYTES)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        let mapped = down.entity_type.wire(kind)?;
        if mapped != source.value().0 {
            e.replace(&source, &VarInt(mapped))?;
        }
        e.bytes(POSITION)?;
        let motion = e.read::<LpVec3>()?;
        e.remove(&motion)?;
        e.bytes(ANGLES)?;
        if kind == newer::FALLING_BLOCK {
            e.map_var_int(&down.block_state)?;
        } else {
            e.read::<VarInt>()?;
        }
        let end = e.here();
        e.insert(&end, &velocity(*motion.value()))?;
        if e.rest().is_empty() {
            Ok(())
        } else {
            Err(MALFORMED)
        }
    })
}

fn player_index(index: u8) -> u8 {
    match index {
        15 => 18,
        16 => 17,
        17 => 15,
        18 => 16,
        index => index,
    }
}

fn npc_index(index: u8) -> u8 {
    match index {
        15 => 18,
        16 => 17,
        index => index,
    }
}

fn written_serializer(serializer: i32) -> Option<i32> {
    match serializer {
        serializer if KEPT_SERIALIZERS.contains(&serializer) => Some(serializer),
        serializer if SHIFTED_SERIALIZERS.contains(&serializer) => serializer.checked_add(1),
        VECTOR | QUATERNION => serializer.checked_sub(1),
        _ => None,
    }
}

fn source_serializer(serializer: i32) -> Option<i32> {
    let newer = if serializer < FIRST_SHIFTED_BY_773 {
        serializer
    } else {
        serializer.checked_add(1)?
    };
    NEWER_SERIALIZERS
        .clone()
        .find(|id| newer_serializer(*id) == Some(newer))
}

fn removed(kind: Option<u32>, index: u8) -> bool {
    match kind {
        Some(newer::MANNEQUIN) => index >= PROFILE_INDEX,
        Some(newer::COPPER_GOLEM) => index >= GOLEM_FIRST_REMOVED,
        _ => false,
    }
}

fn parrot(value: i32) -> Result<NbtCompound, TranslateError> {
    let mut compound = NbtCompound::new();
    if value > 0 {
        compound.put_string(ID, PARROT.to_string());
        compound.put_int(VARIANT, value.checked_sub(1).ok_or(MALFORMED)?);
    }
    Ok(compound)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subject {
    Npc,
    Entity,
}

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    subject: Subject,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<NpcData, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = match entity_type(hop, session, entity, newer::PLAYER)? {
        Some(newer::MANNEQUIN) if subject == Subject::Entity => None,
        kind => kind,
    };
    let mut degraded = 0u64;
    let mut untyped_high = false;
    let mut data = NpcData::default();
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
            let mut source_index = ENTITY_DATA_END;
            let entry = e.span(|e| {
                let index_field = e.read::<u8>()?;
                let index = *index_field.value();
                if index == ENTITY_DATA_END {
                    return Ok(None);
                }
                if kind.is_none() && index >= FIRST_CHANGED_INDEX {
                    untyped_high = true;
                    return Ok(None);
                }
                source_index = index;
                seen = seen.saturating_add(1);
                let serializer_field = e.read::<VarInt>()?;
                let source = serializer_field.value().0;
                let newer_id = source_serializer(source).ok_or(MALFORMED)?;
                let Some(written) = written_serializer(source).filter(|_| !removed(kind, index))
                else {
                    lost = lost.saturating_add(removed_loss(kind, index, source, e, &mut data)?);
                    mapped_value(&mut stacks, e, newer_id)?;
                    return Ok(Some(Entry::Removed));
                };
                let written_index = match kind {
                    Some(newer::PLAYER) => player_index(index),
                    Some(newer::MANNEQUIN) => npc_index(index),
                    _ => index,
                };
                if written_index != index {
                    e.replace(&index_field, &written_index)?;
                }
                if kind == Some(newer::PLAYER)
                    && matches!(index, LEFT_SHOULDER | RIGHT_SHOULDER)
                    && source == OPTIONAL_UNSIGNED_INT
                {
                    e.replace(&serializer_field, &VarInt(COMPOUND))?;
                    let value = e.read::<VarInt>()?;
                    let compound = parrot(value.value().0)?;
                    e.replace(&value, &compound)?;
                    return Ok(Some(Entry::Kept));
                }
                if written != source {
                    e.replace(&serializer_field, &VarInt(written))?;
                }
                if kind == Some(newer::ITEM_DISPLAY) && index == DISPLAY_CONTEXT && source == BYTE {
                    let context = e.read::<u8>()?;
                    if *context.value() == ON_SHELF {
                        e.replace(&context, &FIXED)?;
                        lost = lost.saturating_add(1);
                    }
                    return Ok(Some(Entry::Kept));
                }
                lost = lost.saturating_add(mapped_value(&mut stacks, e, newer_id)?);
                Ok(Some(Entry::Kept))
            })?;
            match *entry.value() {
                None => return Ok(()),
                Some(Entry::Removed) => e.remove(&entry)?,
                Some(Entry::Kept) => {
                    kept = kept.saturating_add(1);
                    if subject == Subject::Npc {
                        keep(&mut data.values, source_index, entry.bytes());
                    }
                }
            }
        }
    })?;
    stacks.count(lost);
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
        return Ok(data);
    }
    session.count_degraded(degraded);
    Ok(data)
}

fn removed_loss(
    kind: Option<u32>,
    index: u8,
    source: i32,
    e: &Editor<'_, '_>,
    data: &mut NpcData,
) -> Result<u64, TranslateError> {
    if kind != Some(newer::MANNEQUIN) {
        return Ok(u64::from(source == RESOLVABLE_PROFILE));
    }
    let first = e.rest().first().copied();
    match index {
        PROFILE_INDEX if source == RESOLVABLE_PROFILE => {
            let mut probe = e.rest();
            let read = profile::read_773(&mut probe)?;
            data.properties = Some(read.properties.to_vec());
            Ok(0)
        }
        IMMOVABLE => Ok(u64::from(first == Some(TRUE))),
        DESCRIPTION => Ok(u64::from(first.is_some_and(|byte| byte != ABSENT))),
        _ => Ok(0),
    }
}

fn keep(values: &mut Vec<NpcValue>, index: u8, entry: &[u8]) {
    match values.iter_mut().find(|value| value.index == index) {
        Some(value) => {
            value.entry.clear();
            value.entry.extend_from_slice(entry);
        }
        None => values.push(NpcValue {
            index,
            entry: entry.to_vec(),
        }),
    }
}

fn mapped_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    entity_value(
        e,
        &ENTITY_DATA_775,
        serializer,
        &HOVERS,
        |e, value| match value {
            IdValue::Stack => stack::down(stacks, e),
            IdValue::Profile => {
                let mut rest = e.rest();
                SHAPES_773
                    .check(ComponentType(PROFILE), &mut rest, 0)
                    .map_err(|_| MALFORMED)?;
                e.read_to(rest).map(drop)
            }
            IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
            IdValue::OptionalBlockState => e.map_optional_block_state(&down.block_state),
            IdValue::Particle => particle(stacks, e),
        },
    )
}

pub(crate) fn level_particles(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    map_level_particles(
        stacks,
        edits,
        target::LEVEL_PARTICLES,
        LEVEL_PARTICLES_HEAD_773,
        body,
        out,
        particle,
    )
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    match id {
        newer_particle::DRAGON_BREATH
        | newer_particle::FLASH
        | newer_particle::EFFECT
        | newer_particle::INSTANT_EFFECT => {
            let options =
                e.span(|e| particle_options(stacks, e, &PARTICLES_773, id, stack::down))?;
            e.remove(&options)?;
            stacks.count(1);
            Ok(())
        }
        _ => particle_options(stacks, e, &PARTICLES_773, id, stack::down),
    }
}
