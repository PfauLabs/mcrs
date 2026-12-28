use mcrs_minecraft_block_behaviour::{BlockBehaviour, WorldKinds};
use mcrs_minecraft_engine_block::{BakedDrops, BlockBake, BlockTablesPlugin};
use mcrs_minecraft_engine_block_update::{BlockDrops, NoBlockLoot};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InertBlocks;

impl BlockBehaviour<WorldKinds> for InertBlocks {}

impl BlockDrops for InertBlocks {
    type Loot = NoBlockLoot;
}

pub const INERT_BLOCK_TABLES: BlockTablesPlugin<InertBlocks, InertBlocks> = BlockTablesPlugin {
    bake: BlockBake {
        rules: |_, _| InertBlocks,
        drops: |_, _, _| BakedDrops {
            drops: InertBlocks,
            loot: NoBlockLoot,
        },
    },
};
