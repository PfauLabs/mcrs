use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_field::{EntityDataTable, EntityDataValue, IdValue};

use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, MALFORMED, Records, Remaps, SessionState, TranslateError,
};

use crate::stack::{StackWalk, Stacks};
use crate::text::Hovers;

pub struct AddedEntity {
    pub entity: i32,
    pub kind: u32,
}

pub fn add_entity(
    down: &Remaps,
    edits: &mut Edits,
    target: i32,
    substitute: impl FnOnce(u32) -> Option<i32>,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<AddedEntity, TranslateError> {
    let falling_block = down.entity_type.from().falling_block();
    let mut added = AddedEntity { entity: 0, kind: 0 };
    out.edit(edits, target, body, |e| {
        added.entity = e.read::<VarInt>()?.value().0;
        e.bytes(16)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        added.kind = kind;
        let mapped = match substitute(kind) {
            Some(mapped) => mapped,
            None => down.entity_type.wire(kind)?,
        };
        e.replace_var_int(&source, mapped)?;
        e.bytes(head::POSITION_BYTES)?;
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

pub fn entity_type(
    session: &SessionState,
    entity: i32,
) -> Result<Option<EntityType>, TranslateError> {
    if session.player == Some(entity) {
        return Ok(Some(EntityType::Player));
    }
    let Some(kind) = session.entities.get(&entity) else {
        return Ok(None);
    };
    let native = u16::try_from(*kind).map_err(|_| TranslateError::Internal)?;
    EntityType::from_protocol_id(native)
        .map(Some)
        .ok_or(TranslateError::Internal)
}

#[derive(Clone, Copy)]
pub struct Walks {
    pub stack: StackWalk,
    pub particle: StackWalk,
}

pub fn map_entity_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
    hovers: &Hovers,
    walks: Walks,
) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    entity_value(
        e,
        &down.from.entity_data,
        serializer,
        hovers,
        |e, value| match value {
            IdValue::Stack => (walks.stack)(stacks, e),
            IdValue::Profile => {
                let mut rest = e.rest();
                let profile = down.from.profile().ok_or(MALFORMED)?;
                down.from
                    .stacks
                    .check(ComponentType(profile), &mut rest, 0)
                    .map_err(|_| MALFORMED)?;
                e.read_to(rest).map(drop)
            }
            IdValue::BlockState => e.map_var_int(&down.block_state).map(drop),
            IdValue::OptionalBlockState => e.map_optional_block_state(&down.block_state),
            IdValue::Particle => (walks.particle)(stacks, e),
        },
    )
}

fn entity_value<'a>(
    e: &mut Editor<'a, '_>,
    table: &EntityDataTable,
    serializer: i32,
    hovers: &Hovers,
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
            let text = e.read::<WireNbt>()?;
            return hovers.text(e, &text);
        }
        EntityDataValue::OptionalText => return hovers.optional_text(e),
        EntityDataValue::Compound => e.read::<WireNbt>().map(drop),
        EntityDataValue::InlinePaintingVariant => Err(TranslateError::Unsupported),
        EntityDataValue::Particles => {
            let count = e.read::<VarInt>()?.value().0;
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
