use bevy_app::{App, FixedUpdate, Plugin, Update};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_host::HostNoticeSystems;
use mcrs_minecraft_engine_tick::{GameTickSystems, tick_runs_normally};

use crate::advance_time_rule::apply_advance_time_rule;
use crate::clear_weather_count::{advance_weather, weather_moves};
use crate::difficulty_requests::DifficultyRequestsPlugin;
use crate::sprint_report::{report_sprint, sprint_reported};

pub struct ServerStatePlugin;

impl Plugin for ServerStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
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
