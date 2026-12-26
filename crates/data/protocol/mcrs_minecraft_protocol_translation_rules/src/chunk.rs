use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{
    BIT_SET_WORD_BYTES, BLOCK_ENTITY_HEADER_BYTES, DirectWidth, LIGHT_BIT_SETS, MapError,
    NON_AIR_COUNT_BYTES, POSITION_BYTES, SectionKind, WireContainer, WireLayout, WordCount,
    direct_bits,
};
use mcrs_minecraft_nbt::{COMPOUND_ID, END_ID, LONG_ARRAY_ID};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{
    ConnectionState, Decode, Encode, PacketSide, RawBytes, VarInt, VarLong,
};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, HopContext, MALFORMED, Records, Remap, Schema, SessionState, TranslateError,
};
use mcrs_minecraft_text::field_name::COMPONENTS;
use mcrs_voxel::{LocalPos, SectionPos, SectionUpdate};
use smallvec::SmallVec;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkLight {
    Kept,
    Words,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectStates {
    KeptWidth,
    RegistryWidth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockEntityTypes {
    Kept,
    Mapped,
}

#[derive(Clone, Copy, Debug)]
pub struct AddedBlockEntity {
    pub key: &'static str,
    pub block: fn(u32) -> bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ChunkRules {
    pub counts: SectionCounts,
    pub light: ChunkLight,
    pub direct_states: DirectStates,
    pub types: BlockEntityTypes,
    pub added: Option<AddedBlockEntity>,
    pub saved: Option<fn(&mut NbtTag) -> u64>,
    pub heightmaps: Option<&'static [(i32, &'static str)]>,
}

pub type QuartWalk<S> =
    fn(&SessionState, &mut S, SectionPos, &mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>;

impl ChunkRules {
    pub const KEPT: Self = Self {
        counts: SectionCounts {
            read: NON_AIR_COUNT_BYTES,
            kept: NON_AIR_COUNT_BYTES,
        },
        light: ChunkLight::Kept,
        direct_states: DirectStates::KeptWidth,
        types: BlockEntityTypes::Kept,
        added: None,
        saved: None,
        heightmaps: None,
    };
}

#[derive(Clone, Copy, Debug)]
struct SavedStep {
    types: Option<Remap>,
    saved: Option<fn(&mut NbtTag) -> u64>,
}

#[derive(Clone, Copy, Debug)]
struct Addition {
    states: Remap,
    block: fn(u32) -> bool,
    kind: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct ChunkPlan {
    target: i32,
    counts: SectionCounts,
    states: Remap,
    blocks: WireLayout,
    light: ChunkLight,
    heightmaps: Option<&'static [(i32, &'static str)]>,
    addition: Option<Addition>,
    steps: SmallVec<[SavedStep; 1]>,
}

impl ChunkPlan {
    #[must_use]
    pub fn new<'r>(
        route: impl Iterator<Item = (ChunkRules, &'r HopContext)> + Clone,
    ) -> Option<Self> {
        let (first, source) = route.clone().next()?;
        let (last, target) = route.clone().last()?;
        let (from, to) = (source.newer, target.older);
        let packet = Domain::Packets(ConnectionState::Game, PacketSide::Clientbound);
        let id = u32::try_from(play_clientbound::LEVEL_CHUNK_WITH_LIGHT).ok()?;
        let id = Remap::new(Schema::native(), to, packet).ok()?.get(id)?;
        let mut plan = Self {
            target: i32::try_from(id).ok()?,
            counts: SectionCounts {
                read: first.counts.read,
                kept: last.counts.kept,
            },
            states: Remap::new(from, to, Domain::BlockState).ok()?,
            blocks: WireLayout::default(),
            light: ChunkLight::Kept,
            heightmaps: None,
            addition: None,
            steps: SmallVec::new(),
        };
        for (rules, hop) in route {
            if rules.direct_states == DirectStates::RegistryWidth {
                let states = hop.older.domain_len(Domain::BlockState)?;
                plan.blocks.direct_bits = Some(direct_bits(usize::try_from(states).ok()?));
            }
            if rules.light == ChunkLight::Words {
                plan.light = ChunkLight::Words;
            }
            if rules.heightmaps.is_some() {
                plan.heightmaps = rules.heightmaps;
                plan.blocks.words = WordCount::Written;
            }
            let types = match rules.types {
                BlockEntityTypes::Kept => None,
                BlockEntityTypes::Mapped => Some(hop.down.block_entity_type?),
            };
            if let Some(Addition { kind, .. }) = &mut plan.addition {
                *kind = kind.and_then(|kind| types.map_or(Some(kind), |types| types.get(kind)));
            }
            if let Some(added) = rules.added {
                let names = hop.down.to.block_entity_types?.names();
                let kind = names.iter().position(|name| *name == added.key)?;
                plan.addition = Some(Addition {
                    states: Remap::new(from, hop.newer, Domain::BlockState).ok()?,
                    block: added.block,
                    kind: Some(u32::try_from(kind).ok()?),
                });
            }
            if types.is_some() || rules.saved.is_some() {
                plan.steps.push(SavedStep {
                    types,
                    saved: rules.saved,
                });
            }
        }
        Some(plan)
    }

    fn keeps_block_entities(&self) -> bool {
        self.steps.is_empty() && self.addition.is_none() && self.light == ChunkLight::Kept
    }
}

pub struct ChunkScratch<'s> {
    pub sections: &'s mut Vec<u8>,
    pub entries: &'s mut Vec<u8>,
    pub biomes: &'s mut Vec<u8>,
}

pub fn level_chunk(
    plan: &ChunkPlan,
    session: &SessionState,
    body: &[u8],
    scratch: ChunkScratch<'_>,
    out: &mut Records<'_>,
    quarts: Option<impl FnMut(SectionPos, &mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>>,
) -> Result<u64, TranslateError> {
    out.write(plan.target, |out| {
        write_chunk(plan, session, body, scratch, out, quarts)
    })
}

fn write_chunk(
    plan: &ChunkPlan,
    session: &SessionState,
    body: &[u8],
    ChunkScratch {
        sections,
        entries,
        biomes,
    }: ChunkScratch<'_>,
    out: &mut Vec<u8>,
    mut quarts: Option<
        impl FnMut(SectionPos, &mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
    >,
) -> Result<u64, TranslateError> {
    let mut input = body;
    let position = split(&mut input, 2 * size_of::<i32>())?;
    out.extend_from_slice(position);
    let (x, z) = <(i32, i32)>::decode(&mut &*position).map_err(|_| MALFORMED)?;
    heightmaps(plan, &mut input, out)?;
    let base = if quarts.is_some() || plan.addition.is_some() {
        session.level_min_y.ok_or(TranslateError::Internal)? >> 4
    } else {
        0
    };
    let mut data = <&[u8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    sections.clear();
    entries.clear();
    let mut additions = 0usize;
    let mut at = SectionPos::new(x, base, z);
    let mut count = 0usize;
    while !data.is_empty() {
        let counts = split(&mut data, plan.counts.read)?;
        sections.extend_from_slice(counts.get(..plan.counts.kept).ok_or(MALFORMED)?);
        let blocks = WireContainer::read::<Blocks>(&mut data, DirectWidth::Declared)
            .map_err(|_| MALFORMED)?;
        if let Some(addition) = &plan.addition {
            let found = add_block_entities(addition, &blocks, at, entries)?;
            additions = additions.checked_add(found).ok_or(MALFORMED)?;
        }
        blocks
            .write_mapped(&mut *sections, plan.blocks, |id| plan.states.map_cell(id))
            .map_err(container_error)?;
        match &mut quarts {
            Some(quarts) if plan.blocks.words == WordCount::Implied => {
                quarts(at, &mut data, sections)?;
            }
            Some(quarts) => {
                biomes.clear();
                quarts(at, &mut data, biomes)?;
                section_biomes(&mut biomes.as_slice(), plan.blocks.words, sections)?;
            }
            None => section_biomes(&mut data, plan.blocks.words, sections)?,
        }
        at.y = at.y.checked_add(1).ok_or(MALFORMED)?;
        count = count.checked_add(1).ok_or(MALFORMED)?;
    }
    if plan.heightmaps.is_some() {
        let height = session.level_height.ok_or(TranslateError::Internal)?;
        if usize::try_from(height >> 4) != Ok(count) {
            return Err(MALFORMED);
        }
    }
    put(out, &sections.as_slice())?;
    if plan.keeps_block_entities() {
        out.extend_from_slice(input);
        return Ok(0);
    }
    let lost = block_entities(plan, &mut input, entries, additions, out)?;
    if plan.light == ChunkLight::Words {
        for _ in 0..LIGHT_BIT_SETS {
            bit_set(&mut input, out)?;
        }
    }
    out.extend_from_slice(input);
    Ok(lost)
}

fn heightmaps(
    plan: &ChunkPlan,
    input: &mut &[u8],
    out: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    let start = *input;
    if plan.heightmaps.is_some() {
        out.push(COMPOUND_ID);
    }
    for _ in 0..length(input)? {
        let kind = VarInt::decode(input).map_err(|_| MALFORMED)?.0;
        let count = length(input)?;
        let longs = split(input, count.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
        let named = plan.heightmaps.unwrap_or_default().iter();
        let Some((_, name)) = named.copied().find(|(id, _)| *id == kind) else {
            continue;
        };
        let name_len = u16::try_from(name.len()).map_err(|_| TranslateError::Internal)?;
        let count = i32::try_from(count).map_err(|_| MALFORMED)?;
        let name = (LONG_ARRAY_ID, name_len, RawBytes(name.as_bytes()));
        put(out, &(name, count, RawBytes(longs)))?;
    }
    if plan.heightmaps.is_some() {
        out.push(END_ID);
    } else {
        let read = start.len().saturating_sub(input.len());
        out.extend_from_slice(start.get(..read).ok_or(TranslateError::Internal)?);
    }
    Ok(())
}

fn add_block_entities(
    Addition {
        states,
        block,
        kind,
    }: &Addition,
    blocks: &WireContainer<'_>,
    at: SectionPos,
    added: &mut Vec<u8>,
) -> Result<usize, TranslateError> {
    let Some(kind) = *kind else {
        return Ok(0);
    };
    let wanted = |id: u16| states.get(u32::from(id)).is_some_and(block);
    if !blocks.holds(wanted) {
        return Ok(0);
    }
    let kind = i32::try_from(kind).map_err(|_| TranslateError::Internal)?;
    let mut cells = [0u16; Blocks::ENTRY_COUNT];
    blocks.unpack(&mut cells).map_err(|_| MALFORMED)?;
    let mut found = 0usize;
    for (index, _) in cells.iter().enumerate().filter(|(_, id)| wanted(**id)) {
        let local = LocalPos::from_index(index);
        let y = i16::try_from(at.block_at(local).y).map_err(|_| TranslateError::Internal)?;
        put(added, &(local.packed_xz(), y, VarInt(kind), END_ID))?;
        found = found.saturating_add(1);
    }
    Ok(found)
}

fn block_entities(
    plan: &ChunkPlan,
    input: &mut &[u8],
    entries: &mut Vec<u8>,
    additions: usize,
    out: &mut Vec<u8>,
) -> Result<u64, TranslateError> {
    let mut lost = 0u64;
    let listed = length(input)?;
    let mut kept = additions;
    for _ in 0..listed {
        let header = split(input, BLOCK_ENTITY_HEADER_BYTES)?;
        let kind = VarInt::decode(input).map_err(|_| MALFORMED)?.0;
        let mut kind = Some(u32::try_from(kind).map_err(|_| MALFORMED)?);
        let mut tag = saved_tag(input)?;
        for SavedStep { types, saved } in &plan.steps {
            if let (Some(types), Some(source)) = (types, kind) {
                kind = types.get(source);
            }
            if kind.is_none() {
                lost = lost.saturating_add(1);
                break;
            }
            if let (Some(saved), Some(tag)) = (saved, &mut tag) {
                lost = lost.saturating_add(saved(tag));
            }
        }
        let Some(kind) = kind else { continue };
        let kind = i32::try_from(kind).map_err(|_| TranslateError::Internal)?;
        put(entries, &(RawBytes(header), VarInt(kind)))?;
        match tag {
            Some(NbtTag::Compound(compound)) => put(entries, &compound)?,
            Some(_) => return Err(TranslateError::Internal),
            None => entries.push(END_ID),
        }
        kept = kept.checked_add(1).ok_or(MALFORMED)?;
    }
    put(out, &VarInt(i32::try_from(kept).map_err(|_| MALFORMED)?))?;
    out.extend_from_slice(entries);
    Ok(lost)
}

fn saved_tag(input: &mut &[u8]) -> Result<Option<NbtTag>, TranslateError> {
    if input.first() == Some(&END_ID) {
        split(input, 1)?;
        return Ok(None);
    }
    without_nbt_budget(|| NbtCompound::decode(input))
        .map(|compound| Some(NbtTag::Compound(compound)))
        .map_err(|_| MALFORMED)
}

fn bit_set(input: &mut &[u8], out: &mut Vec<u8>) -> Result<(), TranslateError> {
    let bytes = split_length(input)?;
    let words = bytes.chunks(BIT_SET_WORD_BYTES).len();
    put(out, &VarInt(i32::try_from(words).map_err(|_| MALFORMED)?))?;
    for word in bytes.chunks(BIT_SET_WORD_BYTES) {
        let mut little = [0u8; BIT_SET_WORD_BYTES];
        for (slot, byte) in little.iter_mut().zip(word) {
            *slot = *byte;
        }
        out.extend_from_slice(&u64::from_le_bytes(little).to_be_bytes());
    }
    Ok(())
}

fn split<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], TranslateError> {
    let (head, rest) = input.split_at_checked(len).ok_or(MALFORMED)?;
    *input = rest;
    Ok(head)
}

fn length(input: &mut &[u8]) -> Result<usize, TranslateError> {
    let raw = VarInt::decode(input).map_err(|_| MALFORMED)?.0;
    usize::try_from(raw).map_err(|_| MALFORMED)
}

fn split_length<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], TranslateError> {
    let len = length(input)?;
    split(input, len)
}

fn put(out: &mut Vec<u8>, value: &impl Encode) -> Result<(), TranslateError> {
    value.encode(out).map_err(|_| TranslateError::Internal)
}

pub fn section_biomes(
    input: &mut &[u8],
    words: WordCount,
    out: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    let start = *input;
    let container =
        WireContainer::read::<NoiseBiomes>(input, DirectWidth::Declared).map_err(|_| MALFORMED)?;
    if words == WordCount::Implied {
        let read = start.len().saturating_sub(input.len());
        out.extend_from_slice(start.get(..read).ok_or(TranslateError::Internal)?);
        return Ok(());
    }
    let layout = WireLayout {
        direct_bits: None,
        words,
    };
    container
        .write_mapped(out, layout, Ok)
        .map_err(container_error)
}

#[must_use]
fn container_error(error: MapError<TranslateError>) -> TranslateError {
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

const ITEM_ID: &str = "id";

pub(crate) fn block_entity_types(hop: &HopContext) -> Result<Remap, TranslateError> {
    hop.down.block_entity_type.ok_or(TranslateError::Internal)
}

pub(crate) fn block_entity_counted(
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<(), TranslateError> {
    *degraded = degraded.saturating_add(block_entity_nbt(e, keys)?);
    Ok(())
}

pub(crate) fn block_entity_nbt(
    e: &mut Editor<'_, '_>,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<u64, TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_ID) {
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
