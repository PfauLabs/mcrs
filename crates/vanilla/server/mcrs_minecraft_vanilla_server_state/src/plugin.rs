use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::prelude::*;
use mcrs_minecraft_command_effects::{AppCommandsExt, Worlds, report_registration};
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_tick::{GameTickSystems, tick_runs_normally};
use mcrs_minecraft_engine_world::DimensionBuilders;

use crate::advance_time_rule::apply_advance_time_rule;
use crate::clear_weather_count::{advance_weather, weather_moves};
use crate::difficulty::DifficultyRequestsPlugin;
use crate::tick::{report_sprint, sprint_reported};
use crate::{difficulty, gamerule, list, stop, tick, time, weather};

pub struct ServerStatePlugin;

impl Plugin for ServerStatePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(apply_advance_time_rule);
        app.add_systems(
            FixedUpdate,
            advance_weather
                .run_if(weather_moves)
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.add_systems(
            Update,
            report_sprint
                .run_if(sprint_reported)
                .in_set(HostNoticeSystems::Reports),
        );
    }
}

pub struct VanillaDifficultyRequestsPlugin;

impl Plugin for VanillaDifficultyRequestsPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DifficultyRequestsPlugin);
    }
}

pub struct ServerStateCommandsPlugin;

impl Plugin for ServerStateCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(|worlds: &mut Worlds<'_>, edit| worlds.edit_clock(edit))
            .add_command_effect(|worlds: &mut Worlds<'_>, edit| worlds.edit_server(edit))
            .add_command_effect(|worlds: &mut Worlds<'_>, request: ShutdownRequest| {
                worlds.world_mut().write_message(request);
            });
        report_registration("time", app.add_command(time::build, time::run));
        report_registration("gamerule", app.add_command(gamerule::build, gamerule::run));
        report_registration("weather", app.add_command(weather::build, weather::run));
        report_registration("tick", app.add_command(tick::build, tick::run));
        report_registration(
            "difficulty",
            app.add_command(difficulty::build, difficulty::run),
        );
        report_registration("list", app.add_command(list::build, list::run));
        report_registration("stop", app.add_command(stop::build, stop::run));
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(list::copy_join_limits);
    }
}
