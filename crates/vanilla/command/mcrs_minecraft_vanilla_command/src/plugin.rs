use crate::{attribute, damage, data, execute, gamemode, kill, mob_hit, summon, teleport};
use bevy_app::{App, Plugin};
use core::fmt::Display;
use mcrs_minecraft_command_effects::AppCommandsExt;

pub struct VanillaCommandsPlugin;

impl Plugin for VanillaCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(teleport::apply)
            .add_command_effect(gamemode::apply)
            .add_command_effect(summon::apply)
            .add_command_effect(summon::apply_item)
            .add_command_effect(mob_hit::apply)
            .add_command_effect(attribute::apply);
        report(
            "execute",
            app.add_modifying_command(execute::build, execute::run, execute::modify),
        );
        report("gamemode", app.add_command(gamemode::build, gamemode::run));
        report("teleport", app.add_command(teleport::build, teleport::run));
        report("summon", app.add_command(summon::build, summon::run));
        report("kill", app.add_command(kill::build, kill::run));
        report("damage", app.add_command(damage::build, damage::run));
        report(
            "attribute",
            app.add_command(attribute::build, attribute::run),
        );
        report("data", app.add_command(data::build, data::run));
    }
}

fn report<T, E: Display>(name: &str, result: Result<T, E>) {
    if let Err(error) = result {
        tracing::error!("{name}: {error}");
    }
}
