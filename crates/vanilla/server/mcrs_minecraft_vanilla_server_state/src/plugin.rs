use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::prelude::*;
use core::fmt::Display;
use mcrs_minecraft_command_effects::{AppCommandsExt, Worlds};
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_tick::{GameTickSystems, tick_runs_normally};
use mcrs_minecraft_engine_world::DimensionBuilders;

use crate::advance_time_rule::apply_advance_time_rule;
use crate::clear_weather_count::{advance_weather, clear_weather_counting};
use crate::tick::{report_sprint, sprint_reported};
use crate::{gamerule, list, tick, time, weather};

pub struct ServerStatePlugin;

impl Plugin for ServerStatePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(apply_advance_time_rule);
        app.add_systems(
            FixedUpdate,
            advance_weather
                .run_if(clear_weather_counting)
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

pub struct ServerStateCommandsPlugin;

impl Plugin for ServerStateCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_command_effect(|worlds: &mut Worlds<'_>, edit| worlds.edit_clock(edit))
            .add_command_effect(|worlds: &mut Worlds<'_>, edit| worlds.edit_server(edit));
        report("time", app.add_command(time::build, time::run));
        report("gamerule", app.add_command(gamerule::build, gamerule::run));
        report("weather", app.add_command(weather::build, weather::run));
        report("tick", app.add_command(tick::build, tick::run));
        report("list", app.add_command(list::build, list::run));
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(list::copy_join_limits);
    }
}

fn report<T, E: Display>(name: &str, result: Result<T, E>) {
    if let Err(error) = result {
        tracing::error!("{name}: {error}");
    }
}
