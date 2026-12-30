use bevy_app::{App, Plugin};
use mcrs_minecraft_command_effects::{AppCommandsExt, Worlds};
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_login::login::JoinLimits;
use mcrs_minecraft_engine_world::DimensionBuilders;

use crate::{difficulty, gamerule, list, stop, tick, time, weather};

pub struct ServerStateCommandsPlugin;

impl Plugin for ServerStateCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(|worlds: &mut Worlds<'_>, edit| worlds.edit_clock(edit))
            .add_command_effect(|worlds: &mut Worlds<'_>, edit| worlds.edit_server(edit))
            .add_command_effect(|worlds: &mut Worlds<'_>, request: ShutdownRequest| {
                worlds.world_mut().write_message(request);
            });
        time::add(app);
        gamerule::add(app);
        weather::add(app);
        tick::add(app);
        difficulty::add(app);
        list::add(app);
        stop::add(app);
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<JoinLimits>();
    }
}
