use bevy_app::{App, FixedFirst, Plugin, SubApp};
use bevy_ecs::prelude::{Commands, Res, resource_changed};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::{BlockConnections, BlockSupport, SupportAndConnections};
use mcrs_minecraft_core::Versioned;
use mcrs_minecraft_engine_block::{
    BlockDropRules, BlockSimulationConfig, BlockSimulationPlugin, DimensionBlockRules, InertBlocks,
};
use mcrs_minecraft_engine_registries::RegistrySnapshot;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_condition_bake::LootRegistriesMissing;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_loot_table_bake::{LootIssue, add_loot_tables, bake_loot_tables};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_registry_load::RegistryAdditions;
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
        app.insert_resource(DimensionBlockRules(add_loot_rules));
        add_loot_tables(&mut app.world_mut().get_resource_or_init::<RegistryAdditions>());
    }
}

struct BakedDrops {
    loot: BakedLoot,
    drops: VanillaBlockDrops,
    issues: Vec<LootIssue>,
}

fn bake_drops(
    blocks: &Blocks,
    registries: &Registries,
    items: &ItemTable,
) -> Result<BakedDrops, LootRegistriesMissing> {
    let (loot, issues) = bake_loot_tables(blocks, registries, items)?;
    let item_count = registries.entries::<Item>().map_or(0, |items| items.len());
    Ok(BakedDrops {
        loot,
        drops: VanillaBlockDrops::new(item_count, blocks.clone()),
        issues,
    })
}

fn rebuild_drop_rules(
    blocks: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    items: Option<Res<ItemTable>>,
    mut commands: Commands,
) {
    let (Some(blocks), Some(registries), Some(items)) = (blocks, registries, items) else {
        return;
    };
    match bake_drops(&blocks, &registries, &items) {
        Ok(baked) => {
            commands.insert_resource(baked.loot);
            commands.insert_resource(BlockDropRules(baked.drops));
        }
        Err(error) => tracing::error!("{error}; the loot checks are unavailable"),
    }
}

fn add_loot_rules(sub_app: &mut SubApp) {
    sub_app.add_systems(
        FixedFirst,
        rebuild_drop_rules.run_if(resource_changed::<Versioned<RegistrySnapshot>>),
    );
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
    let baked = match bake_drops(blocks, registries, items) {
        Ok(baked) => baked,
        Err(error) => {
            tracing::error!("{error}; the blocks drop nothing");
            sub_app.add_plugins(BlockSimulationPlugin::new(InertBlocks, InertBlocks));
            return;
        }
    };
    for issue in &baked.issues {
        tracing::error!("{issue}");
    }
    let (support, issues) = BlockSupport::bake(blocks, registries);
    for issue in &issues {
        tracing::warn!("{issue}");
    }
    let connections = BlockConnections::bake(blocks, registries);
    sub_app.world_mut().insert_resource(baked.loot);
    sub_app.world_mut().insert_resource(support.clone());
    sub_app.world_mut().insert_resource(connections.clone());
    sub_app.add_plugins(BlockSimulationPlugin::new(
        SupportAndConnections {
            support,
            connections,
        },
        baked.drops,
    ));
}
