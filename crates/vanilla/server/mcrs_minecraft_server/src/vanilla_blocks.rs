use bevy_app::{App, AppExit, Plugin};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::{
    BlockConnections, BlockPlacing, BlockSupport, SupportAndConnections,
};
use mcrs_minecraft_enchantment_effects::{LootSources, bake_enchantment_effects};
use mcrs_minecraft_engine_block::{
    BakedDrops, BlockBake, BlockSimulationConfig, BlockTablesPlugin,
};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_loot_table_bake::{add_loot_tables, bake_loot_tables};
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
        app.add_plugins(BlockTablesPlugin {
            bake: BlockBake {
                rules: bake_rules,
                drops: bake_drops,
            },
        });
        add_loot_tables(&mut app.world_mut().get_resource_or_init::<RegistryAdditions>());
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let (Some(registries), Some(blocks), Some(items)) = (
            world.get_resource::<CurrentRegistries>(),
            world.get_resource::<Blocks>(),
            world.get_resource::<ItemTable>(),
        ) else {
            return;
        };
        if refuses_loot(blocks, registries, items) {
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn refuses_loot(blocks: &Blocks, registries: &Registries, items: &ItemTable) -> bool {
    let (loot, loot_issues) = match bake_loot_tables(blocks, registries, items) {
        Ok(baked) => baked,
        Err(error) => {
            tracing::error!("{error}");
            return true;
        }
    };
    for issue in &loot_issues {
        tracing::error!("{issue}");
    }
    let (_, enchantment_issues) = bake_enchantment_effects(
        registries,
        Some(LootSources {
            definitions: blocks,
            items,
            named: &loot.named,
        }),
    );
    let enchantment_issues = match enchantment_issues {
        Ok(issues) => issues,
        Err(error) => {
            tracing::error!("{error}");
            return true;
        }
    };
    for issue in &enchantment_issues {
        tracing::error!("{issue}");
    }
    !(loot_issues.is_empty() && enchantment_issues.is_empty())
}

fn bake_drops(
    blocks: &Blocks,
    registries: &Registries,
    items: &ItemTable,
) -> BakedDrops<VanillaBlockDrops> {
    let loot = match bake_loot_tables(blocks, registries, items) {
        Ok((loot, issues)) => {
            for issue in &issues {
                tracing::error!("{issue}");
            }
            loot
        }
        Err(error) => {
            tracing::error!("{error}; the loot checks are unavailable");
            BakedLoot::empty(*items)
        }
    };
    let item_count = registries.entries::<Item>().map_or(0, |items| items.len());
    BakedDrops {
        drops: VanillaBlockDrops::new(item_count, blocks.clone()),
        loot,
    }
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
    }
}
