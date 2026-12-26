use crate::forceload::ForcedColumns;
use crate::summon::SummonOrder;
use crate::{
    attribute, damage, data, effect, environment_attribute, execute, fill, forceload, gamemode,
    kill, summon, teleport,
};
use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::AppCommandsExt;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob::MobPlugin;

pub struct VanillaCommandsPlugin;

impl Plugin for VanillaCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(teleport::apply)
            .add_command_effect(gamemode::apply)
            .add_command_effect(summon::apply)
            .add_command_effect(summon::apply_item)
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
        app.add_dimension_plugin(ForcedColumnsPlugin);
        app.add_dimension_plugin(fill::FillAnswerPlugin);
        app.add_dimension_plugin(SummonOrderPlugin);
    }
}

#[derive(Clone)]
struct ForcedColumnsPlugin;

impl Plugin for ForcedColumnsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ForcedColumns>();
    }
}

#[derive(Clone)]
struct SummonOrderPlugin;

impl Plugin for SummonOrderPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MobPlugin>() {
            app.add_plugins(MobPlugin);
        }
        app.init_resource::<SummonOrder>();
    }
}
