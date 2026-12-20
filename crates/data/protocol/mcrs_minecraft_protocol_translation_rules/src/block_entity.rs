use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{split_wire, without_nbt_budget};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_layout::{ENTRY_HEADER_BYTES, POSITION_BYTES};
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, HopContext, MALFORMED, Part, Records, Registry, Remap, SessionState,
    TranslateError,
};

const BLOCK_ENTITY_TYPE: &str = "minecraft:block_entity_type";
const END_TAG: u8 = 0;

pub fn block_entity_types(hop: &HopContext) -> Result<Remap, TranslateError> {
    Registry::named(BLOCK_ENTITY_TYPE)
        .and_then(|registry| Remap::new(hop.newer, hop.older, Domain::Registry(registry)).ok())
        .ok_or(TranslateError::Internal)
}

pub fn block_entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    keys: fn(&mut NbtTag) -> u64,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let types = block_entity_types(hop)?;
    let mut input = body.get(POSITION_BYTES..).ok_or(MALFORMED)?;
    let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    if types.get(kind).is_none() {
        session.count_drop();
        return Ok(());
    }
    let degraded = &mut session.counters.degraded;
    out.edit(&mut session.edits, target, body, |e| {
        e.bytes(POSITION_BYTES)?;
        e.map_var_int(&types)?;
        *degraded = degraded.saturating_add(block_entity_nbt(e, keys)?);
        Ok(())
    })
}

pub fn block_entities<'a>(
    e: &mut Editor<'a, '_>,
    types: &Remap,
    keys: fn(&mut NbtTag) -> u64,
    inserted: impl FnOnce(&mut Editor<'a, '_>, &Part<'a, usize>) -> Result<usize, TranslateError>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let count = e.length()?;
    let mut kept = inserted(e, &count)?;
    for _ in 0..*count.value() {
        let entry = e.span(|e| {
            e.bytes(ENTRY_HEADER_BYTES)?;
            let kind = e.read::<VarInt>()?;
            let source = u32::try_from(kind.value().0).map_err(|_| MALFORMED)?;
            let Some(target) = types.get(source) else {
                skip_nbt(e)?;
                return Ok(false);
            };
            if target != source {
                e.replace(
                    &kind,
                    &VarInt(i32::try_from(target).map_err(|_| TranslateError::Internal)?),
                )?;
            }
            *degraded = degraded.saturating_add(block_entity_nbt(e, keys)?);
            Ok(true)
        })?;
        if *entry.value() {
            kept = kept.checked_add(1).ok_or(TranslateError::Internal)?;
        } else {
            e.remove(&entry)?;
            *degraded = degraded.saturating_add(1);
        }
    }
    e.recount(
        &count,
        u32::try_from(kept).map_err(|_| TranslateError::Internal)?,
    )
}

fn skip_nbt(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_TAG) {
        return e.bytes(1).map(drop);
    }
    split_wire(&mut rest).map_err(|_| MALFORMED)?;
    e.read_to(rest).map(drop)
}

pub fn block_entity_counted(
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<(), TranslateError> {
    *degraded = degraded.saturating_add(block_entity_nbt(e, keys)?);
    Ok(())
}

pub fn block_entity_nbt(
    e: &mut Editor<'_, '_>,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<u64, TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_TAG) {
        return e.bytes(1).map(|_| 0);
    }
    let mut compound =
        without_nbt_budget(|| NbtCompound::decode(&mut rest)).map_err(|_| MALFORMED)?;
    let field = e.read_to(rest)?;
    let mut tag = NbtTag::Compound(core::mem::replace(&mut compound, NbtCompound::new()));
    let dropped = keys(&mut tag);
    if let NbtTag::Compound(mapped) = tag {
        compound = mapped;
    }
    e.replace(&field, &compound)?;
    Ok(dropped)
}
