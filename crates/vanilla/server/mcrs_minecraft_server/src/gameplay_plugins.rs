use bevy_app::{App, AppExit, Plugin};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_vanilla_block_place::BlockPlacePlugin;
use mcrs_minecraft_vanilla_death::{DeathDropsPlugin, DeathMessagesPlugin};
use mcrs_minecraft_vanilla_environment_damage::DrowningPlugin;
use mcrs_minecraft_vanilla_mob_loot::{MobLootPlugin, MobLootTables};
use mcrs_minecraft_vanilla_player_attack::PlayerAttackPlugin;

pub struct VanillaBlockPlacePlugin;

impl Plugin for VanillaBlockPlacePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(BlockPlacePlugin);
    }
}

pub struct VanillaPlayerAttackPlugin;

impl Plugin for VanillaPlayerAttackPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(PlayerAttackPlugin);
    }
}

pub struct VanillaDeathDropsPlugin;

impl Plugin for VanillaDeathDropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DeathDropsPlugin);
    }
}

pub struct VanillaDeathMessagesPlugin;

impl Plugin for VanillaDeathMessagesPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DeathMessagesPlugin);
    }
}

pub struct VanillaEnvironmentDamagePlugin;

impl Plugin for VanillaEnvironmentDamagePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DrowningPlugin);
    }
}

pub struct VanillaMobLootPlugin;

impl Plugin for VanillaMobLootPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<MobLootTables>>();
        app.add_dimension_plugin(MobLootPlugin);
    }

    fn finish(&self, app: &mut App) {
        let tables = app
            .world()
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| MobLootTables::bake(registries));
        let Some(tables) = tables else {
            tracing::error!("no loot table registry: add the vanilla blocks before the mob loot");
            app.world_mut().write_message(AppExit::error());
            return;
        };
        app.insert_resource(Baked::new(tables));
    }
}
