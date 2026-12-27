use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_volume::{BlockVolume, SectionBlocks};
use mcrs_voxel::{BlockPos, BlockStateId, LocalPos, SectionPos};

use crate::block::LightRegistry;

const TOP_Y: u8 = SectionPos::SIZE as u8 - 1;

pub fn is_under_open_sky(
    volume: &impl BlockVolume,
    lights: &LightRegistry,
    at: BlockPos,
    covers: impl Fn(BlockStateId) -> bool,
) -> bool {
    let Some(layout) = volume.column_layout() else {
        return false;
    };
    let local = LocalPos::from(at);
    let start = SectionPos::from(at);
    let mut below: Option<VoxelId> = None;
    for section_y in start.y..=layout.max_section_y() {
        let Ok(section) = volume.section(SectionPos::new(start.x, section_y, start.z)) else {
            return false;
        };
        let first = if section_y == start.y { local.y() } else { 0 };
        let last = if section.uniform().is_some() {
            TOP_Y.min(first + 1)
        } else {
            TOP_Y
        };
        for y in first..=last {
            let state = section.get(LocalPos::new(local.x(), y, local.z()));
            let above = VoxelId::from(state);
            if covers(state) || below.is_some_and(|below| lights.breaks_sky_column(above, below)) {
                return false;
            }
            below = Some(above);
        }
    }
    below.is_none_or(|below| !lights.breaks_sky_column(lights.outside(), below))
}
