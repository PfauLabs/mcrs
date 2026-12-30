use crate::forceload::ForcedColumns;
use crate::summon::SummonOrder;
use crate::{
    attribute, damage, data, effect, environment_attribute, execute, fill, forceload, gamemode,
    kill, summon, teleport,
};
use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::AppCommandsExt;
use mcrs_minecraft_engine_damage::DamagePlugin;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity::EntityIndexPlugin;
use mcrs_minecraft_engine_loot::LootBakePlugin;

pub struct VanillaCommandsPlugin;

impl Plugin for VanillaCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(teleport::apply)
            .add_command_effect(gamemode::apply)
            .add_command_effect(summon::apply)
            .add_command_effect(summon::apply_item)
            .add_command_effect(summon::apply_falling_block)
            .add_command_effect(damage::apply)
            .add_command_effect(kill::apply_elsewhere)
            .add_command_effect(kill::apply)
            .add_command_effect(attribute::apply)
            .add_command_effect(effect::apply);
        execute::add(app);
        gamemode::add(app);
        teleport::add(app);
        summon::add(app);
        kill::add(app);
        damage::add(app);
        attribute::add(app);
        environment_attribute::add(app);
        effect::add(app);
        data::add(app);
        fill::add(app);
        forceload::add(app);
        if !app.is_plugin_added::<LootBakePlugin>() {
            app.add_plugins(LootBakePlugin);
        }
        app.add_dimension_plugin(CommandStatePlugin);
    }
}

#[derive(Clone)]
struct CommandStatePlugin;

impl Plugin for CommandStatePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EntityIndexPlugin>() {
            app.add_plugins(EntityIndexPlugin);
        }
        if !app.is_plugin_added::<DamagePlugin>() {
            app.add_plugins(DamagePlugin);
        }
        app.init_resource::<ForcedColumns>();
        app.init_resource::<SummonOrder>();
    }
}
