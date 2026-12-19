use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_776::{IdValue, entity_value};
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Domain, HopContext, MALFORMED, Records, Registry, Remap, Remaps, Schema, SessionState,
    TranslateError, read_var_int,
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

pub(crate) fn add_entity(
    down: &Remaps,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.rewrite(target::ADD_ENTITY, body, |c| {
        c.var_int()?;
        c.bytes(16)?;
        let at = c.at();
        let kind = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
        c.cut(at)?;
        c.put_encoded(&VarInt(down.entity_type.wire(kind)?))?;
        c.bytes(POSITION)?;
        let [low] = c.array()?;
        if low != 0 {
            c.bytes(5)?;
            if low & 4 != 0 {
                c.var_int()?;
            }
        }
        c.bytes(3)?;
        if kind == newer::FALLING_BLOCK {
            c.map_var_int(&down.block_state)?;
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
    let kind = entity_type(hop, session, read_var_int(&mut input)?)?;
    let cube = kind.is_some_and(|kind| CUBE_MOBS.contains(&kind));
    let mut degraded = 0u64;
    let mut untyped_high = false;
    let mut stacks = Stacks::new(&hop.down, &session.holder_ids, &mut degraded);
    let down = stacks.remaps();
    let start = out.buf.len();
    let mut seen = 0usize;
    let mut kept = 0usize;
    out.rewrite(target::SET_ENTITY_DATA, body, |c| {
        c.var_int()?;
        loop {
            let mark = c.mark();
            let at = c.at();
            let [index] = c.array()?;
            if index == ENTITY_DATA_END {
                return Ok(());
            }
            if kind.is_none() && index >= SIZE {
                untyped_high = true;
                return Ok(());
            }
            seen = seen.saturating_add(1);
            if cube && index == CUBE_SIZE {
                c.cut(at)?;
                c.put(&[SIZE])?;
            }
            let serializer = c.var_int()?;
            let lost = entity_value(c, serializer, &HOVERS, |c, value| match value {
                IdValue::Stack => stack::down(&mut stacks, c),
                IdValue::Profile => {
                    let mut rest = c.rest();
                    SHAPES_776
                        .check(ComponentType(PROFILE), &mut rest, 0)
                        .map_err(|_| MALFORMED)?;
                    c.seek(rest)
                }
                IdValue::BlockState => c.map_var_int(&down.block_state).map(drop),
                IdValue::OptionalBlockState => {
                    let at = c.at();
                    let state = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
                    let mapped = if state == 0 {
                        0
                    } else {
                        down.block_state.wire(state)?
                    };
                    c.cut(at)?;
                    c.put_encoded(&VarInt(mapped))
                }
                IdValue::Particle => particle(&mut stacks, c),
            })?;
            stacks.count_drops(lost);
            if cube && CUBE_REMOVED.contains(&index) {
                c.discard(mark)?;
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
    match entity_type(hop, session, i32::from_be_bytes([*a, *b, *c, *d]))? {
        None => session.count_drop(),
        Some(newer::TNT_MINECART) => out.packet(target::ENTITY_EVENT, |buf| {
            buf.put(&[*a, *b, *c, *d, MINECART_FUSE])?;
            Ok(())
        })?,
        Some(_) => return Ok(false),
    }
    Ok(true)
}

fn entity_type(
    hop: &HopContext,
    session: &SessionState,
    entity: i32,
) -> Result<Option<u32>, TranslateError> {
    if session.player == Some(entity) {
        return Ok(Some(newer::PLAYER));
    }
    let Some(kind) = session.entities.get(&entity) else {
        return Ok(None);
    };
    let registry = Registry::named(ENTITY_TYPE).ok_or(TranslateError::Internal)?;
    let native = Remap::new(Schema::native(), hop.newer, Domain::Registry(registry))
        .map_err(|_| TranslateError::Internal)?;
    Ok(native.get(*kind))
}
