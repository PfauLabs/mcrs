use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::{AppCommandsExt, RegistrationError};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;

use super::forced_columns::ForcedColumns;
use super::{fill, forceload};

pub struct WorldCommandsPlugin;

impl Plugin for WorldCommandsPlugin {
    fn build(&self, app: &mut App) {
        report("fill", app.add_command(fill::build, fill::run));
        report(
            "forceload",
            app.add_command(forceload::build, forceload::run),
        );
        app.add_dimension_plugin(ForcedColumnsPlugin);
    }
}

fn report<T>(name: &str, result: Result<T, RegistrationError>) {
    if let Err(error) = result {
        tracing::error!("{name}: {error}");
    }
}

#[derive(Clone)]
struct ForcedColumnsPlugin;

impl Plugin for ForcedColumnsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ForcedColumns>();
    }
}
