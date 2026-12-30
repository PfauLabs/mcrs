use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_v775;

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_protocol_translation_core::{HopContext, Records, TranslateError};

use crate::data::BED_STATES;

pub(crate) const BED: &str = "minecraft:bed";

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

pub(crate) fn bed_data(
    bed: VarInt,
    out: &mut Records<'_>,
    position: BlockPos,
) -> Result<(), TranslateError> {
    out.edit(
        clientbound_v775::play_clientbound::BLOCK_ENTITY_DATA,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &(position, bed, NbtCompound::new()))
        },
    )
}
