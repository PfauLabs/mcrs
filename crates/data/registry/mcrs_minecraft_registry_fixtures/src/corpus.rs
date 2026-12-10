use std::sync::OnceLock;

use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_registries::Tags;
use mcrs_voxel::BlockStateId;

use crate::test_corpus::test_corpus;
use crate::test_registries::test_registries;

pub fn corpus() -> &'static BlockDefinitions {
    &blocks().0
}

pub fn corpus_state_of(voxel: VoxelId) -> Option<BlockStateId> {
    BlockStateId::checked(voxel.0, corpus().state_count())
}

pub fn blocks() -> &'static Blocks {
    &test_corpus().0
}

pub fn block_tags() -> Option<&'static Tags<Block>> {
    static TAGS: OnceLock<Tags<Block>> = OnceLock::new();
    if let Some(tags) = TAGS.get() {
        return Some(tags);
    }
    let tags = test_registries().tags::<Block>()?;
    Some(TAGS.get_or_init(|| tags))
}
