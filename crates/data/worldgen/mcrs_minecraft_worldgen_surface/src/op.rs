use crate::condition::CondId;
use mcrs_minecraft_chunk::VoxelId;

pub(crate) type VeinId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Guard { condition: CondId, skip_to: u32 },
    Block { state: VoxelId },
    Bandlands,
    OreVein { vein: VeinId },
}
