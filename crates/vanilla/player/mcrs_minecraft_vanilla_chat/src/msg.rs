use crate::broadcast::player_body;
use crate::command_chat::{CommandChatEvent, Delivery, Recipient};
use crate::sender::{chat_type, sender};
use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, MessageArgument};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, EffectQueue};
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, VanillaCommands, VanillaContext, message_content, select,
};

#[derive(Clone, Copy)]
pub(crate) struct MsgCommand {
    targets: ArgumentHandle<EntityArgument>,
    message: ArgumentHandle<MessageArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<MsgCommand, BuildError> {
    let msg = registrar.literal(NodeId::ROOT, "msg").id()?;
    let targets = registrar
        .arg(msg, "targets", EntityArgument::PLAYERS)
        .id()?;
    let message = registrar
        .arg(targets.node(), "message", MessageArgument)
        .runs(())
        .id()?;
    registrar.literal(NodeId::ROOT, "tell").redirect(msg).id()?;
    registrar.literal(NodeId::ROOT, "w").redirect(msg).id()?;
    Ok(MsgCommand { targets, message })
}

pub(crate) fn run(
    In(call): In<Call<(), MsgCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut chat: ResMut<EffectQueue<CommandChatEvent>>,
    mut found: Local<SelectionBuffers>,
    mut content_found: Local<SelectionBuffers>,
) -> CommandResult {
    let invocation = &call.invocation;
    let message = context.arg(invocation, call.command.message)?;
    let outgoing = chat_type(&context, rl!("minecraft:msg_command_outgoing"))?;
    let incoming = chat_type(&context, rl!("minecraft:msg_command_incoming"))?;
    let content = message_content(&context, invocation, message, &mut content_found)?;
    let source = &invocation.source;
    let to_source = match (source.player, source.mob) {
        (Some(session), _) => Some(Recipient::Players(PacketTarget::SinglePlayer(session))),
        (None, None) => Some(Recipient::Console),
        (None, Some(_)) => None,
    };
    found.with(|targets| {
        select(
            &context,
            invocation,
            call.command.targets,
            DeadPlayers::Select,
            targets,
        )?;
        if targets.is_empty() {
            return Err(CommandFailure::translate(
                "argument.entity.notfound.player",
                vec![],
            ));
        }
        let count = i32::try_from(targets.len()).map_err(|_| CommandFailure::failed())?;
        let mut deliveries = Vec::with_capacity(targets.len().saturating_mul(2));
        for target in targets.players() {
            if let Some(recipient) = &to_source {
                deliveries.push(Delivery {
                    recipient: recipient.clone(),
                    chat_type: outgoing,
                    target_name: Some(target.display_name()),
                });
            }
            deliveries.push(Delivery {
                recipient: Recipient::Players(PacketTarget::SinglePlayer(target.session)),
                chat_type: incoming,
                target_name: None,
            });
        }
        output.effect(
            &mut chat,
            CommandChatEvent {
                sender: sender(&context, source)?,
                content,
                body: player_body(invocation, message),
                deliveries,
                cancelled: false,
            },
        );
        Ok(count)
    })
}
