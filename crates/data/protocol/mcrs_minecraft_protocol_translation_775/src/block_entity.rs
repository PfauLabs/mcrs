use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, SectionKind, WireContainer};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::split_wire;
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

use mcrs_minecraft_protocol_translation_core::ids::v775;
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, Edits, HopContext, MALFORMED, Part, Records, Registry, Remap, SessionState,
    TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::SECTION_COUNTS_BYTES;

use crate::body;
use crate::data::BED_STATES;
use crate::data::registry_ids::v775::block_entity_type;

const BLOCK_ENTITY_TYPE: &str = "minecraft:block_entity_type";

const END_TAG: u8 = 0;

const POSITION_BYTES: usize = 8;

const ENTRY_HEADER_BYTES: usize = 3;

pub(crate) fn types(hop: &HopContext) -> Result<Remap, TranslateError> {
    Registry::named(BLOCK_ENTITY_TYPE)
        .and_then(|registry| Remap::new(hop.newer, hop.older, Domain::Registry(registry)).ok())
        .ok_or(TranslateError::Internal)
}

pub(crate) fn is_bed(state: u32) -> bool {
    BED_STATES.iter().any(|range| {
        state
            .checked_sub(range.first)
            .is_some_and(|at| at < range.len)
    })
}

pub(crate) fn data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let types = types(hop)?;
    let mut input = body.get(POSITION_BYTES..).ok_or(MALFORMED)?;
    let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    if types.get(kind).is_none() {
        session.count_drop();
        return Ok(());
    }
    let degraded = &mut session.counters.degraded;
    out.edit(
        &mut session.edits,
        v775::play_clientbound::BLOCK_ENTITY_DATA,
        body,
        |e| {
            e.bytes(POSITION_BYTES)?;
            e.map_var_int(&types)?;
            *degraded = degraded.saturating_add(block_entity_nbt(e, body::keys)?);
            Ok(())
        },
    )
}

pub(crate) fn entries(
    e: &mut Editor<'_, '_>,
    types: &Remap,
    sections: &[u8],
    min_y: i32,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let count = e.length()?;
    let mut kept = bed_entries(sections, min_y, e, &count)?;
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
            *degraded = degraded.saturating_add(block_entity_nbt(e, body::keys)?);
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

fn bed_entries<'a>(
    data: &[u8],
    min_y: i32,
    e: &mut Editor<'a, '_>,
    after: &Part<'a, usize>,
) -> Result<usize, TranslateError> {
    let mut input = data;
    let mut cells = [0u16; Blocks::ENTRY_COUNT];
    let mut count = 0usize;
    let mut base = min_y;
    let bed = VarInt(i32::try_from(block_entity_type::BED).map_err(|_| TranslateError::Internal)?);
    while !input.is_empty() {
        input = input.get(SECTION_COUNTS_BYTES..).ok_or(MALFORMED)?;
        let container = WireContainer::read::<Blocks>(&mut input, DirectWidth::Declared)
            .map_err(|_| MALFORMED)?;
        WireContainer::read::<NoiseBiomes>(&mut input, DirectWidth::Declared)
            .map_err(|_| MALFORMED)?;
        let section_y = base;
        base = base
            .checked_add(SectionPos::SIZE as i32)
            .ok_or(TranslateError::Internal)?;
        if container.single().is_some_and(|id| !is_bed(u32::from(id))) {
            continue;
        }
        container.unpack(&mut cells).map_err(|_| MALFORMED)?;
        for (index, id) in cells.iter().enumerate() {
            if !is_bed(u32::from(*id)) {
                continue;
            }
            let local = LocalPos::from_index(index);
            let y = section_y
                .checked_add(i32::from(local.y()))
                .and_then(|y| i16::try_from(y).ok())
                .ok_or(TranslateError::Internal)?;
            e.insert(after, &((local.x() << 4) | local.z(), y, bed, END_TAG))?;
            count = count.checked_add(1).ok_or(TranslateError::Internal)?;
        }
    }
    Ok(count)
}

pub(crate) fn bed_data(
    edits: &mut Edits,
    out: &mut Records<'_>,
    position: BlockPos,
) -> Result<(), TranslateError> {
    let bed = VarInt(i32::try_from(block_entity_type::BED).map_err(|_| TranslateError::Internal)?);
    out.edit(edits, v775::play_clientbound::BLOCK_ENTITY_DATA, &[], |e| {
        let here = e.here();
        e.insert(&here, &(position, bed, NbtCompound::new()))
    })
}

fn skip_nbt(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_TAG) {
        return e.bytes(1).map(drop);
    }
    split_wire(&mut rest).map_err(|_| MALFORMED)?;
    e.read_to(rest).map(drop)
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
