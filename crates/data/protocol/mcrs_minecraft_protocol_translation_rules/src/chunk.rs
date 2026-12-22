use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{
    BLOCK_ENTITY_HEADER_BYTES, DirectWidth, MapError, POSITION_BYTES, WireContainer,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::{split_wire, without_nbt_budget};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol::{RawBytes, VarLong};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Part, Remap, TranslateError,
};
use mcrs_minecraft_text::field_name::COMPONENTS;
use mcrs_voxel::SectionUpdate;

const PROPERTIES: &str = "Properties";
const NAME: &str = "Name";
const REMOVED: char = '!';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting<'a> {
    Defaults(&'a str),
    Present,
}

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
    pub source: &'static str,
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

pub fn item_components(
    item: &mut NbtCompound,
    down: impl FnOnce(&str, &mut NbtCompound) -> u64,
) -> u64 {
    let Some(NbtTag::Compound(components)) = child_mut(item, COMPONENTS) else {
        return 0;
    };
    let mut components = core::mem::replace(components, NbtCompound::new());
    let degraded = down(
        item.get_string(ITEM_ID).unwrap_or_default(),
        &mut components,
    );
    if let Some(slot) = child_mut(item, COMPONENTS) {
        *slot = NbtTag::Compound(components);
    }
    degraded
}

#[must_use]
pub fn source_only_component(layouts: Option<LayoutPair>, key: &str) -> bool {
    let Some(pair) = layouts else {
        return false;
    };
    let Some(component) = DataComponentType::read(key) else {
        return false;
    };
    let older_lacks = pair
        .older
        .data_component_types
        .is_some_and(|order| order.id(component).is_none());
    let newer_has = pair
        .newer
        .data_component_types
        .is_none_or(|order| order.id(component).is_some());
    older_lacks && newer_has
}

#[must_use]
pub fn default_counted(layouts: Option<LayoutPair>, item: &str, key: &str) -> bool {
    layouts
        .and_then(|pair| pair.older.component_defaults)
        .is_some_and(|defaults| defaults.counted(item, key))
}

pub fn components_down(
    layouts: Option<LayoutPair>,
    counting: Counting<'_>,
    components: &mut NbtCompound,
    mut keep: impl FnMut(&str, &mut NbtTag) -> bool,
) -> u64 {
    let mut dropped = 0u64;
    components.child_tags.retain_mut(|(key, value)| {
        let kept = match key.strip_prefix(REMOVED) {
            Some(removed) => !source_only_component(layouts, removed),
            None => !source_only_component(layouts, key) && keep(key, value),
        };
        let counted = match counting {
            Counting::Present => !key.starts_with(REMOVED),
            Counting::Defaults(item) => default_counted(layouts, item, key),
        };
        if !kept && counted {
            dropped = dropped.saturating_add(1);
        }
        kept
    });
    dropped
}

pub fn drop_effects(
    body: &mut NbtTag,
    component: impl Fn(&str) -> bool,
    field: &str,
    source_only: impl Fn(&str) -> bool,
) -> u64 {
    let NbtTag::Compound(root) = body else {
        return 0;
    };
    let Some(NbtTag::Compound(effects)) = child_mut(root, EFFECTS) else {
        return 0;
    };
    let mut removed = 0u64;
    effects.child_tags.retain_mut(|(name, value)| {
        if component(name) {
            removed = removed.saturating_add(1);
            return false;
        }
        if let NbtTag::List(parts) = value {
            let lost = retain_counted(parts, |part| !marked(part, field, &source_only));
            removed = removed.saturating_add(lost);
            return true;
        }
        if marked(value, field, &source_only) {
            removed = removed.saturating_add(1);
            return false;
        }
        true
    });
    removed
}

fn marked(tag: &NbtTag, field: &str, source_only: &impl Fn(&str) -> bool) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound.child_tags.iter().any(|(name, child)| {
            let hit = name == field && matches!(child, NbtTag::String(value) if source_only(value));
            hit || marked(child, field, source_only)
        }),
        NbtTag::List(list) => list.iter().any(|child| marked(child, field, source_only)),
        _ => false,
    }
}

pub fn retain_counted<T>(items: &mut Vec<T>, keep: impl FnMut(&mut T) -> bool) -> u64 {
    let listed = items.len();
    items.retain_mut(keep);
    u64::try_from(listed.saturating_sub(items.len())).unwrap_or(u64::MAX)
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

fn apply_rule(compound: &mut NbtCompound, rule: &BlockRule) {
    let mut values = match child_mut(compound, PROPERTIES) {
        Some(NbtTag::Compound(values)) => core::mem::replace(values, NbtCompound::new()),
        _ => NbtCompound::new(),
    };
    let mapped: Vec<_> = rule
        .mapped
        .iter()
        .filter_map(|property| {
            let current = match values.get(property.source) {
                Some(NbtTag::String(value)) => value.as_str(),
                _ => property.default,
            };
            let row = property.values.iter().find(|row| row.from == current)?;
            Some((property.property, row.to))
        })
        .collect();
    values
        .child_tags
        .retain(|(key, _)| !rule.dropped.contains(&key.as_str()));
    for (property, value) in mapped {
        values.put_string(property, value.to_string());
    }
    for fixed in rule.fixed {
        values.put_string(fixed.property, fixed.value.to_string());
    }
    if !values.is_empty() {
        compound.put(PROPERTIES, NbtTag::Compound(values));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionCounts {
    pub read: usize,
    pub kept: usize,
}

pub fn chunk_sections<'a>(e: &mut Editor<'a, '_>) -> Result<Part<'a, &'a [u8]>, TranslateError> {
    e.bytes(2 * size_of::<i32>())?;
    for _ in 0..*e.length()?.value() {
        e.read::<VarInt>()?;
        let longs = *e.length()?.value();
        e.bytes(longs.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
    }
    e.span(|e| {
        let len = *e.length()?.value();
        e.bytes(len).map(|data| *data.value())
    })
}

pub(crate) fn map_sections(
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

pub(crate) fn map_block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
) -> Result<(), TranslateError> {
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped(out, |id| states.map_cell(id))
        .map_err(translate_error)
}

fn translate_error(error: MapError<TranslateError>) -> TranslateError {
    match error {
        MapError::Map(error) => error,
        MapError::Container(_) => TranslateError::Internal,
    }
}

pub(crate) fn map_section_updates(
    e: &mut Editor<'_, '_>,
    states: &Remap,
) -> Result<(), TranslateError> {
    e.bytes(size_of::<i64>())?;
    let entries = e.length()?;
    for _ in 0..*entries.value() {
        let entry = e.read::<VarLong>()?;
        let VarLong(value) = *entry.value();
        let update = SectionUpdate::unpack(value).ok_or(MALFORMED)?;
        let state = states.map(update.state)?;
        if state != update.state {
            e.replace(&entry, &VarLong(SectionUpdate { state, ..update }.pack()))?;
        }
    }
    Ok(())
}

const END_TAG: u8 = 0;
const ITEM_ID: &str = "id";
const EFFECTS: &str = "effects";

pub fn block_entity_types(hop: &HopContext) -> Result<Remap, TranslateError> {
    hop.down.block_entity_type.ok_or(TranslateError::Internal)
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
            e.bytes(BLOCK_ENTITY_HEADER_BYTES)?;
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

pub(crate) fn block_entity_counted(
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<(), TranslateError> {
    *degraded = degraded.saturating_add(block_entity_nbt(e, keys)?);
    Ok(())
}

pub fn block_entities_counted(
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<(), TranslateError> {
    for _ in 0..*e.length()?.value() {
        e.bytes(BLOCK_ENTITY_HEADER_BYTES)?;
        e.read::<VarInt>()?;
        block_entity_counted(e, degraded, keys)?;
    }
    Ok(())
}

pub fn map_chunk_sections<'a>(
    e: &mut Editor<'a, '_>,
    scratch: &mut Vec<u8>,
    states: &Remap,
    counts: SectionCounts,
) -> Result<&'a [u8], TranslateError> {
    let data = chunk_sections(e)?;
    scratch.clear();
    map_sections(data.value(), scratch, states, counts)?;
    let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
    e.replace_changed(&data, &(VarInt(len), RawBytes(scratch)))?;
    Ok(*data.value())
}

pub(crate) fn block_entity_nbt(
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
    e.replace_changed(&field, &compound)?;
    Ok(dropped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::borrow::ToOwned;
    use alloc::string::String;
    use alloc::vec;

    const BLOCK_NAME: &str = "Name";
    const BLOCK_PROPERTIES: &str = "Properties";

    static RULE: BlockRule = BlockRule {
        block: "minecraft:shelf_mushroom",
        dropped: &["flag"],
        fixed: &[FixedProperty {
            property: "layers",
            value: "3",
        }],
        mapped: &[MappedProperty {
            property: "facing",
            source: "facing",
            default: "north",
            values: &[
                MappedValue {
                    from: "north",
                    to: "south",
                },
                MappedValue {
                    from: "south",
                    to: "north",
                },
            ],
        }],
    };

    fn state(properties: Option<&[(&str, &str)]>) -> NbtCompound {
        let mut compound = NbtCompound::new();
        compound.put_string(BLOCK_NAME, RULE.block.to_owned());
        if let Some(properties) = properties {
            let mut values = NbtCompound::new();
            for (name, value) in properties {
                values.put_string(name, (*value).to_owned());
            }
            compound.put(BLOCK_PROPERTIES, NbtTag::Compound(values));
        }
        compound
    }

    fn properties(compound: &NbtCompound) -> Vec<(String, String)> {
        let Some(NbtTag::Compound(values)) = compound.get(BLOCK_PROPERTIES) else {
            return Vec::new();
        };
        let mut rows: Vec<(String, String)> = values
            .child_tags
            .iter()
            .filter_map(|(key, tag)| Some((key.clone(), tag.extract_string()?.to_owned())))
            .collect();
        rows.sort();
        rows
    }

    #[test]
    fn a_block_rule_drops_maps_and_fixes_the_properties_of_a_state() {
        let row = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let cases = [
            (
                Some(&[("facing", "south"), ("flag", "true"), ("age", "1")][..]),
                vec![row("age", "1"), row("facing", "north"), row("layers", "3")],
            ),
            (None, vec![row("facing", "south"), row("layers", "3")]),
            (
                Some(&[("facing", "west")][..]),
                vec![row("facing", "west"), row("layers", "3")],
            ),
        ];
        for (input, expected) in cases {
            let mut compound = state(input);
            apply_rule(&mut compound, &RULE);
            assert_eq!(properties(&compound), expected, "{input:?}");
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LevelEvents<'a> {
    pub renames: &'a [(i32, i32)],
    pub dropped: &'a [i32],
    pub block_state: &'a [i32],
}

impl LevelEvents<'_> {
    pub const UNCHANGED: LevelEvents<'static> = LevelEvents {
        renames: &[],
        dropped: &[],
        block_state: &[2001, 3008],
    };

    pub(crate) fn edit(
        &self,
        e: &mut Editor<'_, '_>,
        states: &Remap,
    ) -> Result<(), TranslateError> {
        let event = e.read::<i32>()?;
        e.bytes(POSITION_BYTES)?;
        let data = e.read::<i32>()?;
        let source = *event.value();
        if let Some((_, target)) = self.renames.iter().find(|(from, _)| *from == source) {
            e.replace_changed(&event, target)?;
        }
        if self.block_state.contains(&source) {
            let state = u32::try_from(*data.value()).map_err(|_| MALFORMED)?;
            let mapped = i32::try_from(states.map(state)?).map_err(|_| TranslateError::Internal)?;
            e.replace_changed(&data, &mapped)?;
        }
        Ok(())
    }
}
