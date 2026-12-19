use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_776::{IdValue, entity_value};
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Domain, Edits, HopContext, MALFORMED, Records, Registry, Remap, Remaps, Schema, SessionState,
    TranslateError,
};

use crate::body::HOVERS;
use crate::particle::particle;
use crate::registry_ids::v776::data_component_type::PROFILE;
use crate::registry_ids::v776::entity_type as newer;
use crate::stack;

const ENTITY_DATA_END: u8 = 0xFF;
const POSITION: usize = 24;
const ENTITY_TYPE: &str = "minecraft:entity_type";
const CUBE_MOBS: [u32; 3] = [newer::SLIME, newer::MAGMA_CUBE, newer::SULFUR_CUBE];
const CUBE_REMOVED: [u8; 4] = [16, 17, 19, 20];
const CUBE_SIZE: u8 = 18;
const SIZE: u8 = 16;
const TNT_MINECART_FUSE: u8 = 70;
const MINECART_FUSE: u8 = 10;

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

pub(crate) fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = entity_type(hop, session, entity, newer::PLAYER)?;
    let cube = kind.is_some_and(|kind| CUBE_MOBS.contains(&kind));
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
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        loop {
            let entry = e.span(|e| {
                let index_field = e.read::<u8>()?;
                let index = *index_field.value();
                if index == ENTITY_DATA_END {
                    return Ok(None);
                }
                if kind.is_none() && index >= SIZE {
                    untyped_high = true;
                    return Ok(None);
                }
                seen = seen.saturating_add(1);
                if cube && index == CUBE_SIZE {
                    e.replace(&index_field, &SIZE)?;
                }
                let serializer = e.read::<VarInt>()?.value().0;
                let lost = entity_value(e, serializer, &HOVERS, |e, value| match value {
                    IdValue::Stack => stack::down(&mut stacks, e),
                    IdValue::Profile => {
                        let mut rest = e.rest();
                        SHAPES_776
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
                stacks.count_drops(lost);
                Ok(Some(index))
            })?;
            let Some(index) = *entry.value() else {
                return Ok(());
            };
            if cube && CUBE_REMOVED.contains(&index) {
                e.remove(&entry)?;
            } else {
                kept = kept.saturating_add(1);
            }
        }
    })?;
    if untyped_high || (seen > 0 && kept == 0) {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(degraded);
    }
    Ok(())
}

pub(crate) fn entity_event(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let [a, b, c, d, event] = body else {
        return Err(MALFORMED);
    };
    if *event != TNT_MINECART_FUSE {
        return Ok(false);
    }
    match entity_type(
        hop,
        session,
        i32::from_be_bytes([*a, *b, *c, *d]),
        newer::PLAYER,
    )? {
        None => session.count_drop(),
        Some(newer::TNT_MINECART) => {
            out.edit(&mut session.edits, target::ENTITY_EVENT, body, |e| {
                e.bytes(4)?;
                let event = e.read::<u8>()?;
                e.replace(&event, &MINECART_FUSE)
            })?;
        }
        Some(_) => return Ok(false),
    }
    Ok(true)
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
