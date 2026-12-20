use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::entity_data_index::{
    COPPER_GOLEM_WEATHERING_773, ITEM_DISPLAY_CONTEXT_773, IndexMove, MANNEQUIN_DESCRIPTION_773,
    MANNEQUIN_IMMOVABLE_773, MANNEQUIN_MOVES_772, MANNEQUIN_PROFILE_773, MOB_FLAGS,
    PLAYER_LEFT_SHOULDER_773, PLAYER_MOVES_772, PLAYER_RIGHT_SHOULDER_773,
};

use mcrs_minecraft_entity_type_key::entity_type_keys::{ENTITY_TYPE_773, EntityType};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_773;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_field::{ENTITY_DATA_772, ENTITY_DATA_773, EntityDataKind, IdValue};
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
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_773, DataComponentType,
};
use mcrs_minecraft_particle_key::particle_type_keys::{PARTICLE_TYPE_773, ParticleType};

const ANGLES: usize = 3;
const ON_SHELF: u8 = 9;
const FIXED: u8 = 8;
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
    motion.legacy_velocity()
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
        e.bytes(head::UUID_BYTES)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        let mapped = down.entity_type.wire(kind)?;
        if mapped != source.value().0 {
            e.replace(&source, &VarInt(mapped))?;
        }
        e.bytes(head::POSITION_BYTES)?;
        let motion = e.read::<LpVec3>()?;
        e.remove(&motion)?;
        e.bytes(ANGLES)?;
        if ENTITY_TYPE_773.key(kind) == Some(EntityType::FallingBlock) {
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

fn written_serializer(kind: EntityDataKind) -> Option<i32> {
    match kind {
        EntityDataKind::PaintingVariant => {
            ENTITY_DATA_772.id(EntityDataKind::InlinePaintingVariant)
        }
        kind => ENTITY_DATA_772.id(kind),
    }
}

fn removed(kind: Option<EntityType>, index: u8) -> bool {
    match kind {
        Some(EntityType::Mannequin) => index >= MANNEQUIN_PROFILE_773,
        Some(EntityType::CopperGolem) => index >= COPPER_GOLEM_WEATHERING_773,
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
    let kind = match entity_type(session, entity)? {
        Some(EntityType::Mannequin) if subject == Subject::Entity => None,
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
            let mut source_index = METADATA_END;
            let entry = e.span(|e| {
                let index_field = e.read::<u8>()?;
                let index = *index_field.value();
                if index == METADATA_END {
                    return Ok(None);
                }
                if kind.is_none() && index >= MOB_FLAGS {
                    untyped_high = true;
                    return Ok(None);
                }
                source_index = index;
                seen = seen.saturating_add(1);
                let serializer_field = e.read::<VarInt>()?;
                let source = serializer_field.value().0;
                let source_kind = ENTITY_DATA_773.kind(source).ok_or(MALFORMED)?;
                let Some(written) =
                    written_serializer(source_kind).filter(|_| !removed(kind, index))
                else {
                    lost =
                        lost.saturating_add(removed_loss(kind, index, source_kind, e, &mut data)?);
                    mapped_value(&mut stacks, e, source)?;
                    return Ok(Some(Entry::Removed));
                };
                let written_index = match kind {
                    Some(EntityType::Player) => IndexMove::apply(&PLAYER_MOVES_772, index),
                    Some(EntityType::Mannequin) => IndexMove::apply(&MANNEQUIN_MOVES_772, index),
                    _ => index,
                };
                if written_index != index {
                    e.replace(&index_field, &written_index)?;
                }
                if kind == Some(EntityType::Player)
                    && matches!(index, PLAYER_LEFT_SHOULDER_773 | PLAYER_RIGHT_SHOULDER_773)
                    && source_kind == EntityDataKind::OptionalUnsignedInt
                {
                    let compound = ENTITY_DATA_772
                        .id(EntityDataKind::Compound)
                        .ok_or(TranslateError::Internal)?;
                    e.replace(&serializer_field, &VarInt(compound))?;
                    let value = e.read::<VarInt>()?;
                    let compound = parrot(value.value().0)?;
                    e.replace(&value, &compound)?;
                    return Ok(Some(Entry::Kept));
                }
                if written != source {
                    e.replace(&serializer_field, &VarInt(written))?;
                }
                if kind == Some(EntityType::ItemDisplay)
                    && index == ITEM_DISPLAY_CONTEXT_773
                    && source_kind == EntityDataKind::Byte
                {
                    let context = e.read::<u8>()?;
                    if *context.value() == ON_SHELF {
                        e.replace(&context, &FIXED)?;
                        lost = lost.saturating_add(1);
                    }
                    return Ok(Some(Entry::Kept));
                }
                lost = lost.saturating_add(mapped_value(&mut stacks, e, source)?);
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
    kind: Option<EntityType>,
    index: u8,
    source: EntityDataKind,
    e: &Editor<'_, '_>,
    data: &mut NpcData,
) -> Result<u64, TranslateError> {
    let profile = source == EntityDataKind::ResolvableProfile;
    if kind != Some(EntityType::Mannequin) {
        return Ok(u64::from(profile));
    }
    let first = e.rest().first().copied();
    match index {
        MANNEQUIN_PROFILE_773 if profile => {
            let mut probe = e.rest();
            let read = profile::read_773(&mut probe)?;
            data.properties = Some(read.properties.to_vec());
            Ok(0)
        }
        MANNEQUIN_IMMOVABLE_773 => Ok(u64::from(first == Some(TRUE))),
        MANNEQUIN_DESCRIPTION_773 => Ok(u64::from(first.is_some_and(|byte| byte != ABSENT))),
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
        &ENTITY_DATA_773,
        serializer,
        &HOVERS,
        |e, value| match value {
            IdValue::Stack => stack::down(stacks, e),
            IdValue::Profile => {
                let mut rest = e.rest();
                let profile = DATA_COMPONENT_TYPE_773
                    .id_u16(DataComponentType::Profile)
                    .ok_or(MALFORMED)?;
                SHAPES_773
                    .check(ComponentType(profile), &mut rest, 0)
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
    map_level_particles(stacks, edits, target::LEVEL_PARTICLES, body, out, particle)
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    match PARTICLE_TYPE_773.key(id) {
        Some(
            ParticleType::DragonBreath
            | ParticleType::Flash
            | ParticleType::Effect
            | ParticleType::InstantEffect,
        ) => {
            let options = e.span(|e| particle_options(stacks, e, id, stack::down))?;
            e.remove(&options)?;
            stacks.count(1);
            Ok(())
        }
        _ => particle_options(stacks, e, id, stack::down),
    }
}
