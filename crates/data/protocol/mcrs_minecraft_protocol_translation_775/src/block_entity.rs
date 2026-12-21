use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;

use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, SECTION_COUNTS_BYTES, SectionKind, WireContainer};
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_voxel::{BlockPos, LocalPos, SectionPos};

use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Part, Records, TranslateError,
};

use crate::data::BED_STATES;

const END_TAG: u8 = 0;
const BED: &str = "minecraft:bed";

pub(crate) fn bed_type(hop: &HopContext) -> Result<VarInt, TranslateError> {
    let names = hop
        .down
        .to
        .block_entity_types
        .ok_or(TranslateError::Internal)?
        .names();
    let at = names
        .iter()
        .position(|name| *name == BED)
        .ok_or(TranslateError::Internal)?;
    i32::try_from(at)
        .map(VarInt)
        .map_err(|_| TranslateError::Internal)
}

pub(crate) fn is_bed(state: u32) -> bool {
    BED_STATES.iter().any(|range| {
        state
            .checked_sub(range.first)
            .is_some_and(|at| at < range.len)
    })
}

pub(crate) fn bed_entries<'a>(
    bed: VarInt,
    data: &[u8],
    min_y: i32,
    e: &mut Editor<'a, '_>,
    after: &Part<'a, usize>,
) -> Result<usize, TranslateError> {
    let mut input = data;
    let mut cells = [0u16; Blocks::ENTRY_COUNT];
    let mut count = 0usize;
    let mut base = min_y;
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
            e.insert(after, &(local.packed_xz(), y, bed, END_TAG))?;
            count = count.checked_add(1).ok_or(TranslateError::Internal)?;
        }
    }
    Ok(count)
}

pub(crate) fn bed_data(
    bed: VarInt,
    edits: &mut Edits,
    out: &mut Records<'_>,
    position: BlockPos,
) -> Result<(), TranslateError> {
    out.edit(
        edits,
        clientbound_v775::play_clientbound::BLOCK_ENTITY_DATA,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &(position, bed, NbtCompound::new()))
        },
    )
}
