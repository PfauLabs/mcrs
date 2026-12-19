use crate::forceload::ForcedColumns;
use crate::{
    attribute, damage, data, environment_attribute, execute, fill, forceload, gamemode, kill,
    summon, teleport,
};
use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::{AppCommandsExt, report_registration};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_vanilla_command_set::{
    apply_clear, apply_give, build_clear, build_give, run_clear, run_give,
};

pub struct VanillaCommandsPlugin;

impl Plugin for VanillaCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(teleport::apply)
            .add_command_effect(gamemode::apply)
            .add_command_effect(summon::apply)
            .add_command_effect(summon::apply_item)
            .add_command_effect(damage::apply)
            .add_command_effect(kill::apply)
            .add_command_effect(attribute::apply)
            .add_command_effect(apply_give)
            .add_command_effect(apply_clear);
        report_registration(
            "execute",
            app.add_modifying_command(execute::build, execute::run, execute::modify),
        );
        report_registration("gamemode", app.add_command(gamemode::build, gamemode::run));
        report_registration("teleport", app.add_command(teleport::build, teleport::run));
        report_registration("summon", app.add_command(summon::build, summon::run));
        report_registration("kill", app.add_command(kill::build, kill::run));
        report_registration("damage", app.add_command(damage::build, damage::run));
        report_registration(
            "attribute",
            app.add_command(attribute::build, attribute::run),
        );
        report_registration(
            "environmentattribute",
            app.add_command(environment_attribute::build, environment_attribute::run),
        );
        report_registration("data", app.add_command(data::build, data::run));
        report_registration("fill", app.add_command(fill::build, fill::run));
        report_registration(
            "forceload",
            app.add_command(forceload::build, forceload::run),
        );
        report_registration("give", app.add_command(build_give, run_give));
        report_registration("clear", app.add_command(build_clear, run_clear));
        app.add_dimension_plugin(ForcedColumnsPlugin);
    }
}

#[derive(Clone)]
struct ForcedColumnsPlugin;

impl Plugin for ForcedColumnsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ForcedColumns>();
    }
}
