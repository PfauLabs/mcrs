use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::TimeArgument;
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_engine_dimension::{Dimension, HasWeather};
use mcrs_minecraft_engine_shared::{ServerEdit, Weather};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

use crate::plugin::HostWeatherSync;

use crate::weather_cycle::{
    CLEAR_MAX_TICKS, CLEAR_MIN_TICKS, RAIN_MAX_TICKS, RAIN_MIN_TICKS, THUNDER_MAX_TICKS,
    THUNDER_MIN_TICKS, WeatherCycle, WeatherPhase,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeatherCommandEffect {
    pub phase: WeatherPhase,
    pub duration_ticks: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct WeatherCommand {
    clear_duration: ArgumentHandle<TimeArgument>,
    rain_duration: ArgumentHandle<TimeArgument>,
    thunder_duration: ArgumentHandle<TimeArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, WeatherPhase>,
) -> Result<WeatherCommand, BuildError> {
    let weather = registrar
        .literal(NodeId::ROOT, "weather")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;

    let duration_arg = TimeArgument {
        min: 1,
        max: i32::MAX,
    };

    let clear = registrar
        .literal(weather, "clear")
        .runs(WeatherPhase::Clear)
        .in_any_world()
        .id()?;
    let clear_duration = registrar
        .arg(clear, "duration", duration_arg)
        .runs(WeatherPhase::Clear)
        .in_any_world()
        .id()?;

    let rain = registrar
        .literal(weather, "rain")
        .runs(WeatherPhase::Rain)
        .in_any_world()
        .id()?;
    let rain_duration = registrar
        .arg(rain, "duration", duration_arg)
        .runs(WeatherPhase::Rain)
        .in_any_world()
        .id()?;

    let thunder = registrar
        .literal(weather, "thunder")
        .runs(WeatherPhase::Thunder)
        .in_any_world()
        .id()?;
    let thunder_duration = registrar
        .arg(thunder, "duration", duration_arg)
        .runs(WeatherPhase::Thunder)
        .in_any_world()
        .id()?;

    Ok(WeatherCommand {
        clear_duration,
        rain_duration,
        thunder_duration,
    })
}

pub(crate) fn run(
    In(call): In<Call<WeatherPhase, WeatherCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut effects: ResMut<EffectQueue<WeatherCommandEffect>>,
) -> CommandResult {
    let handle = match call.branch {
        WeatherPhase::Clear => call.command.clear_duration,
        WeatherPhase::Rain => call.command.rain_duration,
        WeatherPhase::Thunder => call.command.thunder_duration,
    };
    let duration = context.opt(&call.invocation, handle)?;
    let duration_ticks = match duration {
        Some(ticks) => u32::try_from(ticks).unwrap_or(1),
        None => match call.branch {
            WeatherPhase::Clear => rand::random_range(CLEAR_MIN_TICKS..=CLEAR_MAX_TICKS),
            WeatherPhase::Rain => rand::random_range(RAIN_MIN_TICKS..=RAIN_MAX_TICKS),
            WeatherPhase::Thunder => rand::random_range(THUNDER_MIN_TICKS..=THUNDER_MAX_TICKS),
        },
    };
    output.effect(
        &mut effects,
        WeatherCommandEffect {
            phase: call.branch,
            duration_ticks,
        },
    );
    let key = match call.branch {
        WeatherPhase::Clear => "commands.weather.set.clear",
        WeatherPhase::Rain => "commands.weather.set.rain",
        WeatherPhase::Thunder => "commands.weather.set.thunder",
    };
    output.success(
        &call.invocation,
        Text::translate(key, vec![]),
        Feedback::SourceAndOperators,
    );
    Ok(duration.unwrap_or(-1))
}

pub(crate) fn apply_weather_edit(worlds: &mut Worlds<'_>, edit: WeatherCommandEffect) {
    let (server_edit, host_weather) = match edit.phase {
        WeatherPhase::Clear => (
            ServerEdit::ClearWeather {
                ticks: edit.duration_ticks,
            },
            Weather {
                clear_ticks: edit.duration_ticks,
                ..Weather::default()
            },
        ),
        WeatherPhase::Rain => (
            ServerEdit::RainWeather {
                ticks: edit.duration_ticks,
            },
            Weather {
                clear_ticks: 0,
                rain_ticks: edit.duration_ticks,
                thunder_ticks: edit.duration_ticks,
                raining: true,
                thundering: false,
            },
        ),
        WeatherPhase::Thunder => (
            ServerEdit::ThunderWeather {
                ticks: edit.duration_ticks,
            },
            Weather {
                clear_ticks: 0,
                rain_ticks: edit.duration_ticks,
                thunder_ticks: edit.duration_ticks,
                raining: true,
                thundering: true,
            },
        ),
    };
    worlds.edit_server(server_edit);
    let world = worlds.world_mut();
    if world_has_weather(world) {
        if let Some(mut cycle) = world.get_resource_mut::<WeatherCycle>() {
            match edit.phase {
                WeatherPhase::Clear => cycle.set_clear(edit.duration_ticks),
                WeatherPhase::Rain => cycle.set_rain(edit.duration_ticks),
                WeatherPhase::Thunder => cycle.set_thunder(edit.duration_ticks),
            }
        }
        let local_tick = world
            .get_resource_ref::<Weather>()
            .map(|weather| weather.last_changed());
        if let Some(mut sync) = world.get_resource_mut::<HostWeatherSync>() {
            sync.local_edit = local_tick.map(|tick| (host_weather, tick));
            sync.host_echo = Some(host_weather);
        }
    }
}

fn world_has_weather(world: &mut World) -> bool {
    let mut query = world.query_filtered::<Has<HasWeather>, With<Dimension>>();
    let mut saw_dimension = false;
    for has_weather in query.iter(world) {
        saw_dimension = true;
        if has_weather {
            return true;
        }
    }
    !saw_dimension
}
