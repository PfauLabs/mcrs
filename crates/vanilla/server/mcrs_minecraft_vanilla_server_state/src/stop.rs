use bevy_ecs::prelude::*;
use mcrs_command_graph::{BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback,
};
use mcrs_minecraft_engine_channel::ShutdownRequest;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<(), BuildError> {
    registrar
        .literal(NodeId::ROOT, "stop")
        .requires(PermissionCheck::Require(CommandLevel::Owners))
        .runs(())
        .in_any_world()
        .id()?;
    Ok(())
}

pub(crate) fn run(
    In(call): In<Call<(), ()>>,
    mut output: CommandOutput,
    mut requests: ResMut<EffectQueue<ShutdownRequest>>,
) -> CommandResult {
    output.success(
        &call.invocation,
        Text::translate("commands.stop.stopping", vec![]),
        Feedback::SourceAndOperators,
    );
    output.effect(&mut requests, ShutdownRequest);
    Ok(1)
}
