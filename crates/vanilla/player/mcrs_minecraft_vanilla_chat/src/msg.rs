use crate::broadcast::player_body;
use crate::chat_event::{ChatEvent, Delivery};
use crate::sender::{chat_type, source};
use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command_argument_vanilla::{
    EntityArgument, MessageArgument, MessageText, Selector,
};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Input};
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, VanillaContext, VanillaNodesExt, message_content, select_players,
};

struct Whisper<'a> {
    targets: Selector<'a>,
    message: MessageText<'a>,
}

impl Input for Whisper<'_> {
    type At<'a> = Whisper<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("msg", |msg| {
        let mut msg = msg.alias("tell").alias("w");
        msg.arg("targets", EntityArgument::PLAYERS)
            .arg("message", MessageArgument)
            .runs_with(run, |(targets, message), _| Whisper { targets, message });
    });
}

fn run(
    call: Call<Whisper>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut chat: ResMut<EffectQueue<ChatEvent>>,
    mut found: Local<SelectionBuffers>,
    mut content_found: Local<SelectionBuffers>,
) -> CommandResult {
    let Whisper {
        targets: selector,
        message,
    } = call.input;
    let invocation = call.invocation;
    let outgoing = chat_type(&context, rl!("minecraft:msg_command_outgoing"))?;
    let incoming = chat_type(&context, rl!("minecraft:msg_command_incoming"))?;
    let content = message_content(&context, invocation, message, &mut content_found)?;
    let source = source(&context, &invocation.source)?;
    found.with(|targets| {
        select_players(
            &context,
            &invocation.source,
            &selector,
            DeadPlayers::Select,
            targets,
        )?;
        let count = i32::try_from(targets.len()).map_err(|_| CommandFailure::failed())?;
        let mut deliveries = Vec::with_capacity(targets.len().saturating_add(1));
        let mut listeners = Vec::new();
        for target in targets.players() {
            let own = PacketTarget::SinglePlayer(target.session);
            if let Some(recipient) = &source.recipient {
                deliveries.push(Delivery {
                    recipient: recipient.clone(),
                    chat_type: outgoing,
                    target_name: Some(target.display_name()),
                });
            }
            if source.recipient.as_ref() == Some(&own) {
                deliveries.push(Delivery {
                    recipient: own,
                    chat_type: incoming,
                    target_name: None,
                });
            } else {
                listeners.push(target.session);
            }
        }
        if !listeners.is_empty() {
            deliveries.push(Delivery {
                recipient: PacketTarget::PlayerSet(listeners.into()),
                chat_type: incoming,
                target_name: None,
            });
        }
        output.effect(
            &mut chat,
            ChatEvent {
                player: source.player,
                sender: source.sender,
                content,
                body: player_body(invocation, message),
                deliveries,
                cancelled: false,
            },
        );
        Ok(count)
    })
}
