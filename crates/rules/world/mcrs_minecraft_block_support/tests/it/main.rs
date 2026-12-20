#![cfg(test)]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "test input is written as JSON"
)]

mod block_support;
mod connections;
mod placing;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_registry_fixtures::block_state_in;
use mcrs_voxel::{BlockPos, BlockStateId};

const P: BlockPos = BlockPos::new(0, 64, 0);

type Props<'a> = Vec<(&'a str, &'a str)>;

fn state(defs: &BlockDefinitions, text: &str) -> BlockStateId {
    block_state_in(defs, text).unwrap_or_else(|| panic!("bad block state {text:?}"))
}

fn around(blocks: &[(Direction, BlockStateId)]) -> Vec<(BlockPos, BlockStateId)> {
    blocks.iter().map(|(d, id)| (P + d.normal(), *id)).collect()
}
