use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, MapError, WireContainer};
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{split_wire, without_nbt_budget};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_layout::{ENTRY_HEADER_BYTES, POSITION_BYTES};
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, HopContext, MALFORMED, Part, Records, Registry, Remap, SessionState,
    TranslateError,
};

const PROPERTIES: &str = "Properties";
const NAME: &str = "Name";

pub struct FixedProperty {
    pub property: &'static str,
    pub value: &'static str,
}

pub struct MappedValue {
    pub from: &'static str,
    pub to: &'static str,
}

pub struct MappedProperty {
    pub property: &'static str,
    pub default: &'static str,
    pub values: &'static [MappedValue],
}

pub struct BlockRule {
    pub block: &'static str,
    pub dropped: &'static [&'static str],
    pub fixed: &'static [FixedProperty],
    pub mapped: &'static [MappedProperty],
}

pub fn child_mut<'a>(compound: &'a mut NbtCompound, name: &str) -> Option<&'a mut NbtTag> {
    compound
        .child_tags
        .iter_mut()
        .find(|(key, _)| key == name)
        .map(|(_, tag)| tag)
}

pub fn apply_block_rules(compound: &mut NbtCompound, rules: &[BlockRule]) {
    let Some(NbtTag::String(name)) = compound.get(NAME) else {
        return;
    };
    let rule = rules
        .binary_search_by_key(&name.as_str(), |rule| rule.block)
        .ok()
        .and_then(|at| rules.get(at));
    if let Some(rule) = rule {
        apply_rule(compound, rule);
    }
}

pub fn apply_rule(compound: &mut NbtCompound, rule: &BlockRule) {
    let mut values = match child_mut(compound, PROPERTIES) {
        Some(NbtTag::Compound(values)) => core::mem::replace(values, NbtCompound::new()),
        _ => NbtCompound::new(),
    };
    values
        .child_tags
        .retain(|(key, _)| !rule.dropped.contains(&key.as_str()));
    for property in rule.mapped {
        let current = match values.get(property.property) {
            Some(NbtTag::String(value)) => value.as_str(),
            _ => property.default,
        };
        let mapped = property
            .values
            .iter()
            .find(|row| row.from == current)
            .map(|row| row.to);
        if let Some(value) = mapped {
            values.put_string(property.property, value.to_string());
        }
    }
    for fixed in rule.fixed {
        values.put_string(fixed.property, fixed.value.to_string());
    }
    if !values.is_empty() {
        compound.put(PROPERTIES, NbtTag::Compound(values));
    }
}

pub const SECTION_COUNTS_BYTES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionCounts {
    pub read: usize,
    pub kept: usize,
}

const LOCAL_BITS: u32 = 12;

const LOCAL_MASK: i64 = (1 << LOCAL_BITS) - 1;

pub fn map_sections(
    data: &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    counts: SectionCounts,
) -> Result<(), TranslateError> {
    map_sections_with(data, out, states, counts, copy_biomes)
}

pub fn map_sections_with(
    data: &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    counts: SectionCounts,
    mut biomes: impl FnMut(&mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let mut input = data;
    while !input.is_empty() {
        let (read, rest) = input.split_at_checked(counts.read).ok_or(MALFORMED)?;
        input = rest;
        out.extend_from_slice(read.get(..counts.kept).ok_or(MALFORMED)?);
        map_block_states(&mut input, out, states)?;
        biomes(&mut input, out)?;
    }
    Ok(())
}

pub fn copy_biomes(input: &mut &[u8], out: &mut Vec<u8>) -> Result<(), TranslateError> {
    let start = *input;
    WireContainer::read::<NoiseBiomes>(input, DirectWidth::Declared).map_err(|_| MALFORMED)?;
    out.extend_from_slice(
        start
            .get(..start.len().saturating_sub(input.len()))
            .ok_or(TranslateError::Internal)?,
    );
    Ok(())
}

pub fn map_block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
) -> Result<(), TranslateError> {
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped(out, |id| states.map_cell(id))
        .map_err(translate_error)
}

pub fn map_block_states_direct(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
    direct_bits: u32,
) -> Result<(), TranslateError> {
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped_direct(out, direct_bits, |id| states.map_cell(id))
        .map_err(translate_error)
}

fn translate_error(error: MapError<TranslateError>) -> TranslateError {
    match error {
        MapError::Map(error) => error,
        MapError::Container(_) => TranslateError::Internal,
    }
}

pub fn map_section_updates(e: &mut Editor<'_, '_>, states: &Remap) -> Result<(), TranslateError> {
    e.bytes(size_of::<i64>())?;
    let entries = e.length()?;
    for _ in 0..*entries.value() {
        let entry = e.read::<VarLong>()?;
        let VarLong(value) = *entry.value();
        let source = u32::try_from(value >> LOCAL_BITS).map_err(|_| MALFORMED)?;
        let target = states.map(source)?;
        if target != source {
            let state = i64::from(target);
            e.replace(
                &entry,
                &VarLong((state << LOCAL_BITS) | (value & LOCAL_MASK)),
            )?;
        }
    }
    Ok(())
}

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
