use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::TimeArgument;
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{CommandOutput, EffectQueue, Feedback, NodeCall as Call};
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

const CLEAR_TICKS: core::ops::RangeInclusive<u32> = 12_000..=180_000;

pub(crate) fn add(app: &mut App) {
    app.add_command("weather", |weather| {
        let mut weather = weather.requires(CommandLevel::Gamemasters);
        let mut clear = weather
            .literal("clear")
            .in_any_world()
            .runs_with(run, |(), _| None);
        clear
            .arg(
                "duration",
                TimeArgument {
                    min: 1,
                    max: i32::MAX,
                },
            )
            .in_any_world()
            .runs_with(run, |(duration,), _| Some(duration));
    });
}

fn run(
    call: Call<Option<i32>>,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let duration = call.input;
    let ticks = match duration {
        Some(ticks) => u32::try_from(ticks).unwrap_or_default(),
        None => rand::random_range(CLEAR_TICKS),
    };
    output.effect(&mut changes, ServerEdit::ClearWeather { ticks });
    output.success(
        call.invocation,
        Text::translate("commands.weather.set.clear", vec![]),
        Feedback::SourceAndOperators,
    );
    Ok(duration.unwrap_or(-1))
}
