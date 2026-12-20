use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_field::{EntityDataTable, EntityDataValue, IdValue};

use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, Edits, HopContext, MALFORMED, Records, Registry, Remap, Remaps, Schema,
    SessionState, TranslateError,
};

use crate::text::Hovers;

const ENTITY_TYPE: &str = "minecraft:entity_type";

pub fn add_entity(
    down: &Remaps,
    edits: &mut Edits,
    target: i32,
    falling_block: u32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(edits, target, body, |e| {
        e.read::<VarInt>()?;
        e.bytes(16)?;
        let source = e.read::<VarInt>()?;
        let kind = u32::try_from(source.value().0).map_err(|_| MALFORMED)?;
        let mapped = down.entity_type.wire(kind)?;
        if mapped != source.value().0 {
            e.replace(&source, &VarInt(mapped))?;
        }
        e.bytes(head::POSITION_BYTES)?;
        let low = *e.read::<u8>()?.value();
        if low != 0 {
            e.bytes(5)?;
            if low & 4 != 0 {
                e.read::<VarInt>()?;
            }
        }
        e.bytes(3)?;
        if kind == falling_block {
            e.map_var_int(&down.block_state)?;
        }
        Ok(())
    })
}

pub fn entity_type(
    hop: &HopContext,
    session: &SessionState,
    entity: i32,
    player: u32,
) -> Result<Option<u32>, TranslateError> {
    if session.player == Some(entity) {
        return Ok(Some(player));
    }
    let Some(kind) = session.entities.get(&entity) else {
        return Ok(None);
    };
    let registry = Registry::named(ENTITY_TYPE).ok_or(TranslateError::Internal)?;
    let native = Remap::new(Schema::native(), hop.newer, Domain::Registry(registry))
        .map_err(|_| TranslateError::Internal)?;
    Ok(native.get(*kind))
}

pub fn entity_value<'a>(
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
