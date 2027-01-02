use bevy_math::DVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block::eyes_in_water;
use mcrs_minecraft_block_break::{Miner, rate};
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::break_session::DigTarget;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Stance {
    pub(crate) eye: DVec3,
    pub(crate) width: f32,
    pub(crate) on_ground: OnGround,
}

impl Stance {
    pub(crate) fn target(
        &self,
        blocks: &BlockDefinitions,
        world: &impl BlockVolume,
        pos: BlockPos,
        state: BlockStateId,
    ) -> DigTarget {
        let data = blocks.state(state);
        let miner = Miner {
            item_speed: 1.0,
            harvests: harvests(blocks, state),
            on_ground: self.on_ground.0,
            eyes_in_water: eyes_in_water(blocks, self.eye, self.width, |pos| world.block(pos).ok()),
        };
        DigTarget {
            pos,
            state,
            air: data.flags.contains(BlockStateFlags::IS_AIR),
            rate: rate(data.hardness, &miner),
        }
    }
}

pub(crate) fn harvests(blocks: &BlockDefinitions, state: BlockStateId) -> bool {
    !blocks
        .state(state)
        .flags
        .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS)
}
