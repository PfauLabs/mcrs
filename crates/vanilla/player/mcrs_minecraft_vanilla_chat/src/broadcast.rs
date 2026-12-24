use crate::chat_event::{ChatEvent, Delivery, PlayerBody};
use crate::sender::{chat_type, source};
use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument_vanilla::{MessageArgument, MessageText};
use mcrs_minecraft_command_context::{CommandResult, Invocation};
use mcrs_minecraft_command_effects::{CommandOutput, EffectQueue, Input, NodeCall as Call};
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_vanilla_command_set::{
    SelectionBuffers, VanillaContext, VanillaNodesExt, message_content,
};

struct Broadcast<'a> {
    chat_type: ResourceLocation<'static>,
    message: MessageText<'a>,
}

impl Input for Broadcast<'_> {
    type At<'a> = Broadcast<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("say", |say| {
        say.requires(CommandLevel::Gamemasters)
            .arg("message", MessageArgument)
            .runs_with(run, |(message,), _| Broadcast {
                chat_type: rl!("minecraft:say_command"),
                message,
            });
    });
    app.add_command("me", |mut me| {
        me.arg("action", MessageArgument)
            .runs_with(run, |(message,), _| Broadcast {
                chat_type: rl!("minecraft:emote_command"),
                message,
            });
    });
}

pub(crate) fn player_body(call: &Invocation, message: MessageText<'_>) -> Option<PlayerBody> {
    call.player_message().map(|player| PlayerBody {
        text: message.text().to_owned(),
        timestamp: player.timestamp,
    })
}

fn run(
    call: Call<Broadcast>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut chat: ResMut<EffectQueue<ChatEvent>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let Broadcast {
        chat_type: key,
        message,
    } = call.input;
    let invocation = call.invocation;
    let chat_type = chat_type(&context, key)?;
    let content = message_content(&context, invocation, message, &mut found)?;
    let source = source(&context, &invocation.source)?;
    output.effect(
        &mut chat,
        ChatEvent {
            player: source.player,
            sender: source.sender,
            content,
            body: player_body(invocation, message),
            deliveries: vec![Delivery {
                recipient: PacketTarget::AllPlayers,
                chat_type,
                target_name: None,
            }],
            cancelled: false,
        },
    );
    Ok(1)
}
