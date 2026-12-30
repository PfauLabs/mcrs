use bevy_app::{App, Plugin};
use mcrs_minecraft_engine_block::DimensionBlockRules;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_loot::LootBakePlugin;
use mcrs_minecraft_vanilla_block_place::BlockPlacePlugin;
use mcrs_minecraft_vanilla_death::{DeathDropsPlugin, DeathMessagesPlugin};
use mcrs_minecraft_vanilla_environment_damage::{DrowningPlugin, FireDamagePlugin};
use mcrs_minecraft_vanilla_mob_loot::MobLootPlugin;
use mcrs_minecraft_vanilla_player_attack::PlayerAttackPlugin;

pub struct VanillaBlockPlacePlugin;

impl Plugin for VanillaBlockPlacePlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(BlockPlacePlugin);
    }

    fn finish(&self, app: &mut App) {
        DimensionBlockRules::require(app, "VanillaBlockPlacePlugin");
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
        app.add_dimension_plugin(FireDamagePlugin);
    }
}

pub struct VanillaMobLootPlugin;

impl Plugin for VanillaMobLootPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<LootBakePlugin>() {
            app.add_plugins(LootBakePlugin);
        }
        app.add_dimension_plugin(MobLootPlugin);
    }
}
