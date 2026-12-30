use bevy_math::DVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block::eyes_in_water;
use mcrs_minecraft_block_break::{Miner, rate};
use mcrs_minecraft_motion_state::OnGround;
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockStateId;

pub(crate) fn dig_rate(
    blocks: &BlockDefinitions,
    world: &impl BlockVolume,
    state: BlockStateId,
    eye: DVec3,
    entity_width: f32,
    on_ground: OnGround,
) -> f32 {
    let data = blocks.state(state);
    let miner = Miner {
        item_speed: 1.0,
        harvests: harvests(blocks, state),
        on_ground: on_ground.0,
        eyes_in_water: eyes_in_water(blocks, eye, entity_width, |pos| world.block(pos).ok()),
    };
    rate(data.hardness, &miner)
}

pub(crate) fn harvests(blocks: &BlockDefinitions, state: BlockStateId) -> bool {
    !blocks
        .state(state)
        .flags
        .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS)
}
