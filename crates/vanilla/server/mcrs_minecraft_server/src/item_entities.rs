use bevy_app::{App, Plugin, SubApp};
use mcrs_minecraft_engine_item::ItemPlugin;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed};
use mcrs_minecraft_inventory_server::InventoryServerPlugin;
use mcrs_minecraft_inventory_server_decode::InventoryDecodePlugin;
use mcrs_minecraft_inventory_server_sync::InventorySyncPlugin;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_vanilla_inventory::VanillaInventoryPlugin;
use mcrs_minecraft_vanilla_item_entity::ItemEntityPlugin;

use crate::entity_motion::add_entity_motion;

pub struct VanillaItemEntityPlugin;

impl Plugin for VanillaItemEntityPlugin {
    fn build(&self, app: &mut App) {
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.seed::<ItemTable>();
        builders.add(build_dimension_items);
    }
}

fn build_dimension_items(
    seed: &DimensionSeed,
    _: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    let Some(table) = seed.get::<ItemTable>()?.copied() else {
        tracing::warn!("the host has no item table; the dimension world has no item entities");
        return Ok(());
    };
    add_entity_motion(sub_app);
    sub_app.insert_resource(table);
    sub_app.add_plugins((
        ItemPlugin,
        ItemEntityPlugin,
        VanillaInventoryPlugin,
        InventoryServerPlugin,
        InventoryDecodePlugin,
        InventorySyncPlugin,
    ));
    Ok(())
}
