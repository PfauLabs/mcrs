use crate::command_chat::{CommandChatEvent, Delivery, PlayerBody, Recipient};
use crate::sender::{chat_type, sender};
use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::{MessageArgument, MessageText};
use mcrs_minecraft_command_context::{CommandResult, Invocation};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, EffectQueue};
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_vanilla_command_set::{
    SelectionBuffers, VanillaCommands, VanillaContext, message_content,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Broadcast {
    Say,
    Me,
}

impl Broadcast {
    fn chat_type(self) -> ResourceLocation<'static> {
        match self {
            Self::Say => rl!("minecraft:say_command"),
            Self::Me => rl!("minecraft:emote_command"),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BroadcastCommand {
    say: ArgumentHandle<MessageArgument>,
    me: ArgumentHandle<MessageArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Broadcast>,
) -> Result<BroadcastCommand, BuildError> {
    let say = registrar
        .literal(NodeId::ROOT, "say")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let say = registrar
        .arg(say, "message", MessageArgument)
        .runs(Broadcast::Say)
        .id()?;
    let me = registrar.literal(NodeId::ROOT, "me").id()?;
    let me = registrar
        .arg(me, "action", MessageArgument)
        .runs(Broadcast::Me)
        .id()?;
    Ok(BroadcastCommand { say, me })
}

pub(crate) fn player_body(call: &Invocation, message: MessageText<'_>) -> Option<PlayerBody> {
    call.player_message().map(|player| PlayerBody {
        text: message.text().to_owned(),
        timestamp: player.timestamp,
    })
}

pub(crate) fn run(
    In(call): In<Call<Broadcast, BroadcastCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut chat: ResMut<EffectQueue<CommandChatEvent>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let argument = match call.branch {
        Broadcast::Say => call.command.say,
        Broadcast::Me => call.command.me,
    };
    let invocation = &call.invocation;
    let message = context.arg(invocation, argument)?;
    let chat_type = chat_type(&context, call.branch.chat_type())?;
    let content = message_content(&context, invocation, message, &mut found)?;
    let deliveries = [
        Recipient::Players(PacketTarget::AllPlayers),
        Recipient::ConsoleBroadcast,
    ]
    .into_iter()
    .map(|recipient| Delivery {
        recipient,
        chat_type,
        target_name: None,
    })
    .collect();
    output.effect(
        &mut chat,
        CommandChatEvent {
            sender: sender(&context, &invocation.source)?,
            content,
            body: player_body(invocation, message),
            deliveries,
            cancelled: false,
        },
    );
    Ok(1)
}
