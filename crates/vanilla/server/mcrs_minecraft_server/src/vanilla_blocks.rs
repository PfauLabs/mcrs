use bevy_app::{App, Plugin};
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_support::{
    BlockConnections, BlockParts, BlockPlacing, BlockSupport, SupportAndConnections,
};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block::{BlockBake, BlockSimulationConfig, BlockTablesPlugin};
use mcrs_minecraft_engine_loot::LootBakePlugin;
use mcrs_minecraft_falling_block::GravityStates;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_simulation::{ChainLimit, KernelConfig};
use mcrs_minecraft_vanilla_block_drops::VanillaBlockDrops;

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
        if !app.is_plugin_added::<LootBakePlugin>() {
            app.add_plugins(LootBakePlugin);
        }
        app.add_plugins(BlockTablesPlugin {
            bake: BlockBake {
                rules: bake_rules,
                drops: bake_drops,
            },
        });
    }
}

fn bake_drops(world: &World) -> Result<VanillaBlockDrops, &'static str> {
    let blocks = world.get_resource::<Blocks>().ok_or("Blocks")?;
    let registries = world
        .get_resource::<CurrentRegistries>()
        .ok_or("CurrentRegistries")?;
    let loot = world
        .get_resource::<Baked<BakedLoot>>()
        .ok_or("the baked loot")?;
    let item_count = registries.entries::<Item>().map_or(0, |items| items.len());
    Ok(VanillaBlockDrops::new(
        item_count,
        blocks.clone(),
        loot.clone(),
    ))
}

fn bake_rules(blocks: &Blocks, registries: &Registries) -> SupportAndConnections {
    let (support, issues) = BlockSupport::bake(blocks, registries);
    for issue in &issues {
        tracing::warn!("{issue}");
    }
    SupportAndConnections {
        support,
        connections: BlockConnections::bake(blocks, registries),
        placing: BlockPlacing::bake(blocks),
        parts: BlockParts::bake(blocks),
        gravity: bake_gravity(blocks, registries),
    }
}

fn bake_gravity(blocks: &Blocks, registries: &Registries) -> GravityStates {
    let Some(block_tags) = registries.tags::<Block>() else {
        tracing::error!("the registries declare no block tags; no gravity block falls");
        return GravityStates::default();
    };
    GravityStates::new(blocks, &block_tags)
}
