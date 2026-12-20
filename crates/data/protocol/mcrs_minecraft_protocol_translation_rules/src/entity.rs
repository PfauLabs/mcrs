use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt::WireNbt;

use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, Edits, HopContext, MALFORMED, Records, Registry, Remap, Remaps, Schema,
    SessionState, TranslateError,
};

use crate::key_substitute::Hovers;

const POSITION: usize = 24;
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
        e.bytes(POSITION)?;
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

#[must_use]
pub fn serializer_774(id: i32) -> Option<i32> {
    match id {
        0..=21 => Some(id),
        23 => Some(22),
        25..=28 => Some(id.saturating_sub(2)),
        30 => Some(27),
        32..=42 => Some(id.saturating_sub(4)),
        _ => None,
    }
}

pub fn entity_value<'a>(
    e: &mut Editor<'a, '_>,
    serializer: i32,
    hovers: &Hovers,
    mut ids: impl FnMut(&mut Editor<'a, '_>, IdValue) -> Result<(), TranslateError>,
) -> Result<u64, TranslateError> {
    match *serializer_value(serializer)? {
        Value::Fixed(len) => e.bytes(len).map(drop),
        Value::OptionalFixed(len) => {
            if *e.read::<u8>()?.value() != 0 {
                e.bytes(len)?;
            }
            Ok(())
        }
        Value::VarInt => e.read::<VarInt>().map(drop),
        Value::VarInts(count) => (0..count).try_for_each(|_| e.read::<VarInt>().map(drop)),
        Value::VarLong => e.read::<VarLong>().map(drop),
        Value::String => e.read::<&[u8]>().map(drop),
        Value::Text => {
            let text = e.read::<WireNbt>()?;
            return hovers.text(e, &text);
        }
        Value::OptionalText => return hovers.optional_text(e),
        Value::Particles => {
            let count = e.read::<VarInt>()?.value().0;
            (0..count).try_for_each(|_| ids(e, IdValue::Particle))
        }
        Value::OptionalGlobalPos => {
            if *e.read::<u8>()?.value() != 0 {
                e.read::<&[u8]>()?;
                e.bytes(8)?;
            }
            Ok(())
        }
        Value::Id(id) => ids(e, id),
    }
    .map(|()| 0)
}

fn serializer_value(serializer: i32) -> Result<&'static Value, TranslateError> {
    usize::try_from(serializer)
        .ok()
        .and_then(|index| ENTITY_DATA_SERIALIZERS.get(index))
        .ok_or(MALFORMED)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdValue {
    Stack,
    Profile,
    BlockState,
    OptionalBlockState,
    Particle,
}

#[derive(Clone, Copy)]
enum Value {
    Fixed(usize),
    OptionalFixed(usize),
    VarInt,
    VarInts(usize),
    VarLong,
    String,
    Text,
    OptionalText,
    Particles,
    OptionalGlobalPos,
    Id(IdValue),
}

static ENTITY_DATA_SERIALIZERS: [Value; 43] = [
    Value::Fixed(1),
    Value::VarInt,
    Value::VarLong,
    Value::Fixed(4),
    Value::String,
    Value::Text,
    Value::OptionalText,
    Value::Id(IdValue::Stack),
    Value::Fixed(1),
    Value::Fixed(12),
    Value::Fixed(8),
    Value::OptionalFixed(8),
    Value::VarInt,
    Value::OptionalFixed(16),
    Value::Id(IdValue::BlockState),
    Value::Id(IdValue::OptionalBlockState),
    Value::Id(IdValue::Particle),
    Value::Particles,
    Value::VarInts(3),
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::OptionalGlobalPos,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::Fixed(12),
    Value::Fixed(16),
    Value::Id(IdValue::Profile),
    Value::VarInt,
];
