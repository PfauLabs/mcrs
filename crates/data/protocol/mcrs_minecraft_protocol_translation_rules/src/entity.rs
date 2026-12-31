use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::frame::Subjects;
use mcrs_minecraft_protocol::nbt::Budget;
use mcrs_minecraft_protocol::nbt::NetworkTag;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::{EntityDataTable, EntityDataValue, IdValue};
use mcrs_minecraft_protocol_translation_core::{POSITION_BYTES, UUID_BYTES};

use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, HopContext, MALFORMED, Part, Records, Remap, Remaps, SessionState,
    TranslateError,
};

use crate::stack::StackRules;
use crate::stack::{StackWalk, Stacks};
use crate::text::NbtRules;
use crate::{Ctx, Handled};

pub struct AddedEntity {
    pub entity: i32,
    pub kind: u32,
}

pub fn add_entity(
    down: &Remaps,
    target: i32,
    substitute: impl FnOnce(u32) -> Option<i32>,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<AddedEntity, TranslateError> {
    let falling_block = down.entity_type.from().falling_block();
    let mut added = AddedEntity { entity: 0, kind: 0 };
    out.edit(target, body, |e| {
        added.entity = e.read::<VarInt>()?.value().0;
        e.bytes(UUID_BYTES)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        added.kind = kind;
        let mapped = match substitute(kind) {
            Some(mapped) => mapped,
            None => down.entity_type.wire(kind)?,
        };
        e.replace_var_int(&source, mapped)?;
        e.bytes(POSITION_BYTES)?;
        let low = *e.read::<u8>()?.value();
        if low != 0 {
            e.bytes(5)?;
            if low & 4 != 0 {
                e.read::<VarInt>()?;
            }
        }
        e.bytes(3)?;
        if Some(kind) == falling_block {
            e.map_var_int(&down.block_state)?;
        }
        Ok(())
    })?;
    Ok(added)
}

const ENTITY_ANGLE_BYTES: usize = 3;
const ENTITY_VELOCITY_BYTES: usize = 6;

pub fn map_added_entity(
    hop: &HopContext,
    out: &mut Records<'_>,
    target: i32,
    body: &[u8],
) -> Result<Handled, TranslateError> {
    let falling_block = hop.down.entity_type.from().falling_block();
    out.edit_changed(target, body, |e| {
        e.read::<VarInt>()?;
        e.bytes(UUID_BYTES)?;
        let field = e.read::<VarInt>()?;
        let kind = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
        e.replace_var_int(&field, hop.down.entity_type.wire(kind)?)?;
        e.bytes(POSITION_BYTES)?;
        e.bytes(ENTITY_ANGLE_BYTES)?;
        if Some(kind) == falling_block {
            e.map_var_int(&hop.down.block_state)?;
        } else {
            e.read::<VarInt>()?;
        }
        e.bytes(ENTITY_VELOCITY_BYTES).map(drop)
    })
    .map(Handled::edited)
}

pub fn entity_type(
    hop: &HopContext,
    session: &SessionState,
    entity: i32,
) -> Result<Option<EntityType>, TranslateError> {
    let kind = native_type(session, entity);
    kind.map(|kind| hop_type(hop, kind)).transpose()
}

#[must_use]
pub fn native_type(session: &SessionState, entity: i32) -> Option<u32> {
    let player = Some(EntityType::Player as u32);
    match session.subjects {
        Subjects::Players => player,
        Subjects::Any if session.player == Some(entity) => player,
        Subjects::Any => session.entities.get(entity),
        Subjects::Introduced => session.recent.entity_type(entity),
    }
}

pub fn hop_type(hop: &HopContext, kind: u32) -> Result<EntityType, TranslateError> {
    let source = hop.spawned_type.map(kind)?;
    let key = match hop.down.from.entity_types {
        Some(order) => order.key(source),
        None => u16::try_from(source)
            .ok()
            .and_then(EntityType::from_protocol_id),
    };
    key.ok_or(TranslateError::Internal)
}

pub struct EntityDataRules<S: 'static> {
    pub index: fn(EntityType, u8) -> Option<u8>,
    pub holds: fn(&S) -> bool,
}

impl<S> EntityDataRules<S> {
    pub const KEPT: Self = Self {
        index: |_, index| Some(index),
        holds: |_| false,
    };
}

pub struct EntityRef {
    pub entity: i32,
    pub kind: Option<EntityType>,
}

pub fn entity_ref(
    hop: &HopContext,
    session: &SessionState,
    body: &[u8],
) -> Result<EntityRef, TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    Ok(EntityRef {
        entity,
        kind: entity_type(hop, session, entity)?,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DataEntry {
    Kept,
    Removed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DataEnd {
    Written,
    Dropped,
}

#[derive(Clone, Copy)]
pub struct DataPacket<'b> {
    pub target: i32,
    pub body: &'b [u8],
    pub untyped_from: Option<u8>,
}

pub fn map_entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    out: &mut Records<'_>,
    packet: DataPacket<'_>,
    entry: impl for<'a> FnMut(
        &mut Stacks<'_>,
        &mut Editor<'a, '_>,
        &Part<'a, u8>,
    ) -> Result<DataEntry, TranslateError>,
) -> Result<DataEnd, TranslateError> {
    map_entity_data_with(hop, session, out, packet, entry, |_, _| {})
}

pub fn map_entity_data_with(
    hop: &HopContext,
    session: &mut SessionState,
    out: &mut Records<'_>,
    packet: DataPacket<'_>,
    entry: impl for<'a> FnMut(
        &mut Stacks<'_>,
        &mut Editor<'a, '_>,
        &Part<'a, u8>,
    ) -> Result<DataEntry, TranslateError>,
    kept_entry: impl FnMut(u8, &[u8]),
) -> Result<DataEnd, TranslateError> {
    let end = filter_entity_data(hop, session, out, packet, entry, kept_entry)?;
    if end == DataEnd::Dropped {
        session.count_drop();
    }
    Ok(end)
}

pub fn filter_entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    out: &mut Records<'_>,
    packet: DataPacket<'_>,
    mut entry: impl for<'a> FnMut(
        &mut Stacks<'_>,
        &mut Editor<'a, '_>,
        &Part<'a, u8>,
    ) -> Result<DataEntry, TranslateError>,
    mut kept_entry: impl FnMut(u8, &[u8]),
) -> Result<DataEnd, TranslateError> {
    let mut degraded = 0u64;
    let mut stacks = Stacks::new(
        &hop.down,
        &session.registries.writer.get().holder_ids,
        &mut degraded,
    );
    let start = out.buf.len();
    let mut untyped_high = false;
    let mut seen = 0usize;
    let mut kept = 0usize;
    out.edit(packet.target, packet.body, |e| {
        e.read::<VarInt>()?;
        loop {
            let span = e.span(|e| {
                let index_field = e.read::<u8>()?;
                let index = *index_field.value();
                if index == METADATA_END {
                    return Ok(None);
                }
                if packet.untyped_from.is_some_and(|from| index >= from) {
                    untyped_high = true;
                    return Ok(None);
                }
                seen = seen.saturating_add(1);
                let outcome = entry(&mut stacks, e, &index_field)?;
                Ok(Some((index, outcome)))
            })?;
            let Some((index, outcome)) = *span.value() else {
                return Ok(());
            };
            match outcome {
                DataEntry::Removed => e.remove(&span)?,
                DataEntry::Kept => {
                    kept = kept.saturating_add(1);
                    kept_entry(index, span.bytes());
                }
            }
        }
    })?;
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        Ok(DataEnd::Dropped)
    } else {
        session.count_degraded(degraded);
        Ok(DataEnd::Written)
    }
}

#[derive(Clone, Copy)]
pub struct Walks {
    pub rules: &'static StackRules,
    pub particle: StackWalk,
}

pub fn map_entity_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
    walks: Walks,
) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    entity_value(
        e,
        &down.from.entity_data,
        serializer,
        walks.rules.nbt,
        |e, value| match value {
            IdValue::Stack => walks.rules.down(stacks, e),
            IdValue::Profile => {
                let mut rest = e.rest();
                let profile = down.from.profile().ok_or(MALFORMED)?;
                down.from
                    .stacks
                    .check(
                        ComponentType(profile),
                        &mut rest,
                        0,
                        &mut Budget::unlimited(),
                    )
                    .map_err(|_| MALFORMED)?;
                e.read_to(rest).map(drop)
            }
            IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
            IdValue::OptionalBlockState => map_optional_block_state(e, &down.block_state),
            IdValue::Particle => (walks.particle)(stacks, e),
        },
    )
}

fn map_optional_block_state(e: &mut Editor<'_, '_>, states: &Remap) -> Result<(), TranslateError> {
    let source = e.read::<VarInt>()?;
    let state = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
    let mapped = if state == 0 { 0 } else { states.wire(state)? };
    e.replace_var_int(&source, mapped)
}

fn entity_value<'a>(
    e: &mut Editor<'a, '_>,
    table: &EntityDataTable,
    serializer: i32,
    nbt_rules: &NbtRules,
    mut ids: impl FnMut(&mut Editor<'a, '_>, IdValue) -> Result<(), TranslateError>,
) -> Result<u64, TranslateError> {
    match table.value(serializer).ok_or(MALFORMED)? {
        EntityDataValue::Bool => e.bytes(1).map(drop),
        EntityDataValue::Fixed(len) => e.bytes(len).map(drop),
        EntityDataValue::OptionalFixed(len) => {
            if *e.read::<u8>()?.value() != 0 {
                e.bytes(len)?;
            }
            Ok(())
        }
        EntityDataValue::VarInt => e.read::<VarInt>().map(drop),
        EntityDataValue::VarInts(count) => {
            (0..count).try_for_each(|_| e.read::<VarInt>().map(drop))
        }
        EntityDataValue::VarLong => e.read::<VarLong>().map(drop),
        EntityDataValue::String => e.read::<&[u8]>().map(drop),
        EntityDataValue::Text => {
            let text = e.read::<NetworkTag>()?;
            return nbt_rules.text(e, &text);
        }
        EntityDataValue::OptionalText => return nbt_rules.optional_text(e),
        EntityDataValue::Compound => e.read::<NetworkTag>().map(drop),
        EntityDataValue::InlinePaintingVariant => {
            if e.read::<VarInt>()?.value().0 == 0 {
                e.read::<VarInt>()?;
                e.read::<VarInt>()?;
                e.read::<&[u8]>()?;
                let title = nbt_rules.optional_text(e)?;
                return Ok(title.saturating_add(nbt_rules.optional_text(e)?));
            }
            Ok(())
        }
        EntityDataValue::Particles => {
            let count = *e.length()?.value();
            (0..count).try_for_each(|_| ids(e, IdValue::Particle))
        }
        EntityDataValue::OptionalGlobalPos => {
            if *e.read::<u8>()?.value() != 0 {
                e.read::<&[u8]>()?;
                e.bytes(8)?;
            }
            Ok(())
        }
        EntityDataValue::Id(id) => ids(e, id),
    }
    .map(|()| 0)
}

pub struct AttributeEntry<'a> {
    pub entity: i32,
    pub attribute: u32,
    pub base: Part<'a, f64>,
    pub modifiers: &'a [u8],
}

pub fn update_attributes<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    seen: impl for<'a> Fn(
        &HopContext,
        &mut S,
        &mut Editor<'a, '_>,
        &AttributeEntry<'a>,
    ) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let (hop, target) = (c.hop, c.target()?);
    let attributes = hop
        .down
        .attribute
        .as_ref()
        .ok_or(TranslateError::Internal)?;
    let state = &mut *c.state;
    let start = c.out.buf.len();
    let mut removed = 0u64;
    let mut kept = 0u32;
    let changed = c.out.edit_changed(target, frame.body, |e| {
        let entity = e.read::<VarInt>()?.value().0;
        let count = e.length()?;
        for _ in 0..*count.value() {
            let entry = e.span(|e| {
                let field = e.read::<VarInt>()?;
                let attribute = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
                let mapped = attributes.get(attribute);
                if let Some(mapped) = mapped {
                    let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
                    e.replace_var_int(&field, mapped)?;
                }
                let base = e.read::<f64>()?;
                let modifiers = e.span(|e| {
                    for _ in 0..*e.length()?.value() {
                        e.read::<(&[u8], f64, VarInt)>()?;
                    }
                    Ok(())
                })?;
                let entry = AttributeEntry {
                    entity,
                    attribute,
                    base,
                    modifiers: modifiers.bytes(),
                };
                seen(hop, state, e, &entry)?;
                Ok(mapped.is_some())
            })?;
            if *entry.value() {
                kept = kept.saturating_add(1);
            } else {
                e.remove(&entry)?;
                removed = removed.saturating_add(1);
            }
        }
        e.recount(&count, kept)
    })?;
    if removed > 0 && kept == 0 {
        c.out.buf.truncate(start);
        c.session.count_drop();
        return Ok(Handled::Done);
    }
    c.session.count_degraded(removed);
    Ok(Handled::edited(changed))
}
