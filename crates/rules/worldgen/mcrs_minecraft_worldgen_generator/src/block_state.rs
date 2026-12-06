use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::block_state::BlockState as ProtoBlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_worldgen_feature::template::{PaletteState, ResolvedState};
use mcrs_voxel::BlockStateId;

pub(crate) fn state_of(blocks: &BlockDefinitions, voxel: VoxelId) -> Option<BlockStateId> {
    BlockStateId::checked(voxel.0, blocks.state_count())
}

pub fn try_resolve_state(
    blocks: &BlockDefinitions,
    state: &ProtoBlockState,
) -> Option<BlockStateId> {
    let block = blocks.block(state.name.as_str())?;
    let mut id = block.default_state_id;
    for (property, value) in state.properties.iter().flatten() {
        id = block.with_text(id, property, value)?;
    }
    Some(id)
}

pub(crate) const DYNAMIC_SHAPE_BLOCKS: &[&str] = &[
    Block::MovingPiston.as_static_str(),
    Block::ShulkerBox.as_static_str(),
    Block::WhiteShulkerBox.as_static_str(),
    Block::OrangeShulkerBox.as_static_str(),
    Block::MagentaShulkerBox.as_static_str(),
    Block::LightBlueShulkerBox.as_static_str(),
    Block::YellowShulkerBox.as_static_str(),
    Block::LimeShulkerBox.as_static_str(),
    Block::PinkShulkerBox.as_static_str(),
    Block::GrayShulkerBox.as_static_str(),
    Block::LightGrayShulkerBox.as_static_str(),
    Block::CyanShulkerBox.as_static_str(),
    Block::PurpleShulkerBox.as_static_str(),
    Block::BlueShulkerBox.as_static_str(),
    Block::BrownShulkerBox.as_static_str(),
    Block::GreenShulkerBox.as_static_str(),
    Block::RedShulkerBox.as_static_str(),
    Block::BlackShulkerBox.as_static_str(),
    Block::Bamboo.as_static_str(),
    Block::Scaffolding.as_static_str(),
    Block::PowderSnow.as_static_str(),
    Block::Icicle.as_static_str(),
    Block::PointedDripstone.as_static_str(),
    Block::SulfurSpike.as_static_str(),
];

pub fn resolve_palette_state(
    blocks: &BlockDefinitions,
    state: &PaletteState,
) -> Option<ResolvedState> {
    let proto = ProtoBlockState {
        name: state.id.clone(),
        properties: state.properties.clone(),
    };
    let id = try_resolve_state(blocks, &proto)?;
    let full_block = blocks
        .state(id)
        .flags
        .contains(BlockStateFlags::IS_COLLISION_SHAPE_FULL_BLOCK)
        && !DYNAMIC_SHAPE_BLOCKS.contains(&state.id.as_str());
    Some(ResolvedState {
        id: VoxelId(id.number()),
        full_block,
    })
}
