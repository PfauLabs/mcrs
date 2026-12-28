use bevy_app::{App, AppExit, Plugin};
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_loot_table_bake::{add_loot_tables, bake_loot_tables};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_load::RegistryAdditions;

pub struct LootBakePlugin;

impl Plugin for LootBakePlugin {
    fn build(&self, app: &mut App) {
        add_loot_tables(&mut app.world_mut().get_resource_or_init::<RegistryAdditions>());
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<BakedLoot>>();
    }

    fn finish(&self, app: &mut App) {
        if let Err(missing) = bake(app.world_mut()) {
            tracing::error!(
                "the loot tables cannot be baked because {missing} is missing; the registries \
                 did not load, or LootBakePlugin comes before the plugin that loads them"
            );
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn bake(world: &mut World) -> Result<(), &'static str> {
    let blocks = world.get_resource::<Blocks>().ok_or("Blocks")?;
    let registries = world
        .get_resource::<CurrentRegistries>()
        .ok_or("CurrentRegistries")?;
    let items = world.get_resource::<ItemTable>().ok_or("ItemTable")?;
    let (loot, issues) =
        bake_loot_tables(blocks, registries, items).map_err(|_| "a loot registry")?;
    for issue in &issues {
        tracing::error!("{issue}");
    }
    world.insert_resource(Baked::new(loot));
    Ok(())
}
