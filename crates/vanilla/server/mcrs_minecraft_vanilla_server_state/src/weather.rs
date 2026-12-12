use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::TimeArgument;
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback,
};
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

const CLEAR_TICKS: core::ops::RangeInclusive<u32> = 12_000..=180_000;

#[derive(Clone, Copy)]
pub(crate) struct WeatherCommand {
    duration: ArgumentHandle<TimeArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<WeatherCommand, BuildError> {
    let weather = registrar
        .literal(NodeId::ROOT, "weather")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let clear = registrar
        .literal(weather, "clear")
        .runs(())
        .in_any_world()
        .id()?;
    let duration = registrar
        .arg(
            clear,
            "duration",
            TimeArgument {
                min: 1,
                max: i32::MAX,
            },
        )
        .runs(())
        .in_any_world()
        .id()?;
    Ok(WeatherCommand { duration })
}

pub(crate) fn run(
    In(call): In<Call<(), WeatherCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let duration = context.opt(&call.invocation, call.command.duration)?;
    let ticks = match duration {
        Some(ticks) => u32::try_from(ticks).unwrap_or_default(),
        None => rand::random_range(CLEAR_TICKS),
    };
    output.effect(&mut changes, ServerEdit::ClearWeather { ticks });
    output.success(
        &call.invocation,
        Text::translate("commands.weather.set.clear", vec![]),
        Feedback::SourceAndOperators,
    );
    Ok(duration.unwrap_or(-1))
}
