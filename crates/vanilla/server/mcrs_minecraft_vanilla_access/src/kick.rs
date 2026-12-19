use bevy_ecs::prelude::{In, Local};
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, MessageArgument};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, VanillaCommands, VanillaContext, message_content, select,
};

#[derive(Clone, Copy)]
pub(crate) struct KickCommand {
    targets: ArgumentHandle<EntityArgument>,
    reason: ArgumentHandle<MessageArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<KickCommand, BuildError> {
    let kick = registrar
        .literal(NodeId::ROOT, "kick")
        .requires(PermissionCheck::Require(CommandLevel::Admins))
        .id()?;
    let targets = registrar
        .arg(kick, "targets", EntityArgument::PLAYERS)
        .runs(())
        .in_any_world()
        .id()?;
    let reason = registrar
        .arg(targets.node(), "reason", MessageArgument)
        .runs(())
        .in_any_world()
        .id()?;
    Ok(KickCommand { targets, reason })
}

pub(crate) fn run(
    In(call): In<Call<(), KickCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    let reason = match context.opt(&call.invocation, command.reason)? {
        Some(message) => message_content(&context, &call.invocation, message, &mut found)?,
        None => Text::translate("multiplayer.disconnect.kicked", vec![]),
    };
    found.with(|targets| {
        select(
            &context,
            &call.invocation,
            command.targets,
            DeadPlayers::Select,
            targets,
        )?;
        if targets.is_empty() {
            return Err(CommandFailure::translate(
                "argument.entity.notfound.player",
                vec![],
            ));
        }
        let kicked =
            i32::try_from(targets.players().count()).map_err(|_| CommandFailure::failed())?;
        for target in targets.players() {
            output.send(to(
                target.session,
                PacketPayload::Disconnect(reason.clone()),
            ));
            output.success(
                &call.invocation,
                Text::translate(
                    "commands.kick.success",
                    vec![target.display_name(), reason.clone()],
                ),
                Feedback::SourceAndOperators,
            );
        }
        Ok(kicked)
    })
}
