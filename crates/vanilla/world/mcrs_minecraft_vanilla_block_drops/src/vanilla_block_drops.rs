use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::{BlockDrops, DroppingBlock};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_location_predicate::BlockHost;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{LootContext, LootInputs, Tool};
use mcrs_minecraft_loot_table::{BakedLoot, BlockLootCause, KeyedSeed, LootScratch, LootSource};
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Clone, Debug)]
pub struct VanillaBlockDrops {
    item_count: usize,
    blocks: Blocks,
    loot: Baked<BakedLoot>,
}

impl VanillaBlockDrops {
    #[must_use]
    pub fn new(item_count: usize, blocks: Blocks, loot: Baked<BakedLoot>) -> Self {
        Self {
            item_count,
            blocks,
            loot,
        }
    }
}

impl BlockDrops for VanillaBlockDrops {
    fn drops(
        &self,
        block: &DroppingBlock,
        block_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        drops: &mut Vec<ItemStack>,
    ) {
        let loot = &*self.loot;
        let table = self
            .blocks
            .state(block.state)
            .loot
            .and_then(|id| loot.tables.block_table(id));
        let Some(table) = table else {
            return;
        };
        let Some(mut context) = LootContext::try_new(ContextKeySet::Block) else {
            return;
        };
        context.origin = Some(DVec3::new(
            f64::from(block.at.x) + 0.5,
            f64::from(block.at.y) + 0.5,
            f64::from(block.at.z) + 0.5,
        ));
        context.block_state = Some(block.state);
        context.tool = Some(block.tool.as_ref().map_or(Tool::Empty, Tool::Stack));
        context.this_entity = block.breaker;
        let random = loot.tables.keyed_stream(KeyedSeed {
            world: block.world_seed,
            table,
            tick: block.tick,
            source: LootSource::Block {
                at: block.at,
                turn: block.turn,
                cause: match block.breaker {
                    Some(_) => BlockLootCause::Break,
                    None => BlockLootCause::Removal,
                },
            },
        });
        let mut stacks = Vec::new();
        let rolled = random.and_then(|mut random| {
            loot.tables.roll(
                table,
                LootInputs {
                    named: &loot.named,
                    context: &context,
                    world: &BlockHost::<_, Entity>::new(block_at),
                },
                &mut random,
                &mut LootScratch::new(),
                &mut stacks,
            )
        });
        if let Err(error) = rolled {
            tracing::warn!("a block table did not roll: {error}");
            return;
        }
        drops.extend(stacks.into_iter().flatten().filter_map(|stack| {
            Id::<Item>::checked(stack.kind().0, self.item_count).map(|_| stack)
        }));
    }
}
