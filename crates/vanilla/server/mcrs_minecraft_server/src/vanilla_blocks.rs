use bevy_app::{App, Plugin, SubApp};
use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_engine_block::{
    BlockSimulationConfig, BlockSimulationPlugin, DimensionBlockRules, InertBlocks,
};
use mcrs_minecraft_engine_block_update::{BlockDrops, DroppingBlock};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::{LootContext, Tool};
use mcrs_minecraft_loot_table::{KeyedSeed, LootScratch, LootTables, add_loot_tables};
use mcrs_minecraft_predicate::BlockHost;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_load::RegistryAdditions;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_simulation::{ChainLimit, KernelConfig};
use mcrs_voxel::{BlockPos, BlockStateId};

pub struct VanillaBlocksPlugin {
    pub chain_limit: ChainLimit,
}

impl Default for VanillaBlocksPlugin {
    fn default() -> Self {
        Self {
            chain_limit: KernelConfig::default().chain_limit,
        }
    }
}

impl Plugin for VanillaBlocksPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(BlockSimulationConfig(KernelConfig {
            chain_limit: self.chain_limit,
            ..KernelConfig::default()
        }));
        app.insert_resource(DimensionBlockRules(add_loot_rules));
        add_loot_tables(&mut app.world_mut().get_resource_or_init::<RegistryAdditions>());
    }
}

#[derive(Clone, Debug)]
pub struct VanillaBlockDrops {
    loot: LootTables,
    item_count: usize,
    blocks: Blocks,
}

impl BlockDrops for VanillaBlockDrops {
    fn drops(
        &self,
        block: &DroppingBlock,
        block_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        drops: &mut Vec<ItemStack>,
    ) {
        let table = self
            .blocks
            .state(block.state)
            .loot
            .and_then(|loot| self.loot.block_table(loot));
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
        let random = self.loot.keyed_stream(KeyedSeed {
            world: block.world_seed,
            table,
            origin: block.at,
            tick: block.tick,
            cause: match block.breaker {
                Some(_) => BREAK,
                None => REMOVAL,
            },
        });
        let mut stacks = Vec::new();
        let rolled = random.and_then(|mut random| {
            self.loot.roll(
                table,
                &context,
                &BlockHost::<_, Entity>::new(block_at),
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

const BREAK: u64 = 1;
const REMOVAL: u64 = 2;

fn add_loot_rules(sub_app: &mut SubApp) {
    let world = sub_app.world();
    let parts = (
        world.get_resource::<Blocks>(),
        world.get_resource::<CurrentRegistries>(),
        world.get_resource::<ItemTable>(),
    );
    let (Some(blocks), Some(registries), Some(items)) = parts else {
        tracing::warn!("the dimension world has no registries; its blocks drop nothing");
        sub_app.add_plugins(BlockSimulationPlugin::new(InertBlocks, InertBlocks));
        return;
    };
    let (loot, issues) = match LootTables::bake(blocks, registries, items) {
        Ok(baked) => baked,
        Err(error) => {
            tracing::error!("{error}; the blocks drop nothing");
            sub_app.add_plugins(BlockSimulationPlugin::new(InertBlocks, InertBlocks));
            return;
        }
    };
    for issue in &issues {
        tracing::error!("{issue}");
    }
    let (support, issues) = BlockSupport::bake(blocks, registries);
    for issue in &issues {
        tracing::warn!("{issue}");
    }
    let drops = VanillaBlockDrops {
        loot,
        item_count: registries.entries::<Item>().map_or(0, |items| items.len()),
        blocks: blocks.clone(),
    };
    sub_app.world_mut().insert_resource(support.clone());
    sub_app.add_plugins(BlockSimulationPlugin::new(support, drops));
}
