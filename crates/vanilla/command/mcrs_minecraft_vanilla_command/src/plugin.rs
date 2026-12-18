use crate::forceload::ForcedColumns;
use crate::{
    attribute, damage, data, environment_attribute, execute, experience, fill, forceload, gamemode,
    kill, setblock, summon, teleport,
};
use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::{AppCommandsExt, report_registration};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;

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
            .add_command_effect(experience::apply);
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
        report_registration("setblock", app.add_command(setblock::build, setblock::run));
        report_registration(
            "experience",
            app.add_command(experience::build_experience, experience::run),
        );
        report_registration("xp", app.add_command(experience::build_xp, experience::run));
        report_registration(
            "forceload",
            app.add_command(forceload::build, forceload::run),
        );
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
