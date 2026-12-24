use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{CommandOutput, EffectQueue, Feedback, NodeCall as Call};
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

pub(crate) fn add(app: &mut App) {
    app.add_command("stop", |stop| {
        stop.requires(CommandLevel::Owners).in_any_world().runs(run);
    });
}

fn run(
    call: Call,
    mut output: CommandOutput,
    mut requests: ResMut<EffectQueue<ShutdownRequest>>,
) -> CommandResult {
    output.success(
        call.invocation,
        Text::translate("commands.stop.stopping", vec![]),
        Feedback::SourceAndOperators,
    );
    output.effect(&mut requests, ShutdownRequest);
    Ok(1)
}
