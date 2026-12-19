use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, SectionKind, WireContainer};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

use mcrs_minecraft_protocol_translation_core::ids::v775;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Domain, HopContext, MALFORMED, Records, Registry, Remap, SessionState, TranslateError,
    read_var_int, take,
};

use crate::body;
use crate::data::BED_STATES;
use crate::data::registry_ids::v775::block_entity_type;

const BLOCK_ENTITY_TYPE: &str = "minecraft:block_entity_type";

pub(crate) const SECTION_COUNTS_BYTES: usize = 4;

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
    let mut input = body;
    take(&mut input, POSITION_BYTES)?;
    let kind = read_var_int(&mut input)?;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    if types.get(kind).is_none() {
        session.count_drop();
        return Ok(());
    }
    let degraded = &mut session.counters.degraded;
    out.rewrite(v775::play_clientbound::BLOCK_ENTITY_DATA, body, |c| {
        c.bytes(POSITION_BYTES)?;
        c.map_var_int(&types)?;
        *degraded = degraded.saturating_add(nbt(c)?);
        Ok(())
    })
}

pub(crate) fn entries(
    c: &mut Cursor<'_, '_>,
    types: &Remap,
    sections: &[u8],
    min_y: i32,
    session: &mut SessionState,
) -> Result<(), TranslateError> {
    let at = c.at();
    let count = c.length()?;
    c.cut(at)?;
    let mark = c.mark();
    c.put_encoded(&VarInt(i32::try_from(count).map_err(|_| MALFORMED)?))?;
    let mut kept = bed_entries(sections, min_y, c)?;
    for _ in 0..count {
        let entry = c.at();
        c.bytes(ENTRY_HEADER_BYTES)?;
        let kind_at = c.at();
        let kind = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
        let Some(target) = types.get(kind) else {
            skip_nbt(c)?;
            c.cut(entry)?;
            session.count_degraded(1);
            continue;
        };
        if target != kind {
            c.cut(kind_at)?;
            c.put_encoded(&VarInt(
                i32::try_from(target).map_err(|_| TranslateError::Internal)?,
            ))?;
        }
        session.count_degraded(nbt(c)?);
        kept = kept.checked_add(1).ok_or(TranslateError::Internal)?;
    }
    c.set_var_int(
        mark,
        u32::try_from(kept).map_err(|_| TranslateError::Internal)?,
    )
}

fn bed_entries(data: &[u8], min_y: i32, out: &mut Cursor<'_, '_>) -> Result<usize, TranslateError> {
    let mut input = data;
    let mut cells = [0u16; Blocks::ENTRY_COUNT];
    let mut count = 0usize;
    let mut base = min_y;
    while !input.is_empty() {
        take(&mut input, SECTION_COUNTS_BYTES)?;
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
            bed_entry(out, local, y)?;
            count = count.checked_add(1).ok_or(TranslateError::Internal)?;
        }
    }
    Ok(count)
}

fn bed_entry(out: &mut Cursor<'_, '_>, local: LocalPos, y: i16) -> Result<(), TranslateError> {
    out.put(&[(local.x() << 4) | local.z()])?;
    out.put(&y.to_be_bytes())?;
    out.put_encoded(&VarInt(
        i32::try_from(block_entity_type::BED).map_err(|_| TranslateError::Internal)?,
    ))?;
    out.put(&[END_TAG])?;
    Ok(())
}

pub(crate) fn bed_data(out: &mut Records<'_>, position: BlockPos) -> Result<(), TranslateError> {
    out.packet(v775::play_clientbound::BLOCK_ENTITY_DATA, |buf| {
        buf.put_encoded(&position)?;
        buf.put_encoded(&VarInt(
            i32::try_from(block_entity_type::BED).map_err(|_| TranslateError::Internal)?,
        ))?;
        buf.put_encoded(&NbtCompound::new())
    })
}

fn skip_nbt(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    if c.rest().first() == Some(&END_TAG) {
        return c.bytes(1).map(drop);
    }
    c.nbt().map(drop)
}

fn nbt(c: &mut Cursor<'_, '_>) -> Result<u64, TranslateError> {
    let mut rest = c.rest();
    if rest.first() == Some(&END_TAG) {
        return c.bytes(1).map(|_| 0);
    }
    let at = c.at();
    let mut compound =
        without_nbt_budget(|| NbtCompound::decode(&mut rest)).map_err(|_| MALFORMED)?;
    c.seek(rest)?;
    c.cut(at)?;
    let mut tag = NbtTag::Compound(core::mem::replace(&mut compound, NbtCompound::new()));
    let dropped = body::keys(&mut tag);
    if let NbtTag::Compound(mapped) = tag {
        compound = mapped;
    }
    c.put_encoded(&compound)?;
    Ok(dropped)
}
