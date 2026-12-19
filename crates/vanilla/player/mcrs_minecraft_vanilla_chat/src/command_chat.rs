use bevy_ecs::prelude::*;
use mcrs_minecraft_command_effects::Worlds;
use mcrs_minecraft_engine_bus::{
    PacketPayload, PacketTarget, UnsignedPlayerChat, system_chat, to_target,
};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_registries::chat_type::{ChatParameter, ChatType};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDisguisedChat;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::{RawText, Text};

const NOT_SECURE_MARK: &str = "[Not Secure] ";

#[derive(Clone, Debug, PartialEq)]
pub struct ChatSender {
    pub uuid: Option<Uuid>,
    pub name: Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerBody {
    pub text: String,
    pub timestamp: u64,
}

#[derive(Clone, Debug)]
pub enum Recipient {
    Players(PacketTarget),
    Console,
    ConsoleBroadcast,
}

#[derive(Clone, Debug)]
pub struct Delivery {
    pub recipient: Recipient,
    pub chat_type: ChatTypeId,
    pub target_name: Option<Text>,
}

#[derive(Event, Clone, Debug)]
pub struct CommandChatEvent {
    pub sender: ChatSender,
    pub content: Text,
    pub body: Option<PlayerBody>,
    pub deliveries: Vec<Delivery>,
    pub cancelled: bool,
}

pub(crate) fn apply(worlds: &mut Worlds, mut message: CommandChatEvent) {
    let world = worlds.world_mut();
    world.trigger_ref(&mut message);
    if message.cancelled {
        return;
    }
    let (Ok(content), Ok(sender_name)) = (
        RawText::from_text(&message.content),
        RawText::from_text(&message.sender.name),
    ) else {
        tracing::warn!("a chat message of a command does not encode; it is dropped");
        return;
    };
    let player_body = message
        .body
        .as_ref()
        .zip(message.sender.uuid)
        .map(|(body, uuid)| {
            let plain = message.content == Text::text(body.text.clone());
            (body, uuid, (!plain).then(|| content.clone()))
        });
    for delivery in &message.deliveries {
        let target_name = match delivery.target_name.as_ref().map(RawText::from_text) {
            Some(Ok(name)) => Some(name),
            Some(Err(_)) => {
                tracing::warn!("a target name of a chat message does not encode; it is dropped");
                continue;
            }
            None => None,
        };
        let target = match &delivery.recipient {
            Recipient::Players(target) => target.clone(),
            Recipient::Console => {
                to_console(world, console_line(world, &message, delivery));
                continue;
            }
            Recipient::ConsoleBroadcast => {
                let line = console_line(world, &message, delivery);
                to_console_broadcast(world, line);
                continue;
            }
        };
        let payload = match &player_body {
            Some((body, uuid, unsigned_content)) => PacketPayload::PlayerChat(UnsignedPlayerChat {
                sender: *uuid,
                content: body.text.clone(),
                timestamp: body.timestamp,
                unsigned_content: unsigned_content.clone(),
                chat_type: delivery.chat_type,
                sender_name: sender_name.clone(),
                target_name,
            }),
            None => PacketPayload::DisguisedChat(ClientboundDisguisedChat {
                message: content.clone(),
                chat_type: delivery.chat_type,
                sender_name: sender_name.clone(),
                target_name,
            }),
        };
        world.write_message(to_target(target, payload));
    }
}

pub(crate) fn to_console_broadcast(world: &mut World, line: Text) {
    to_console(world, Text::text(NOT_SECURE_MARK) + line);
}

fn to_console(world: &mut World, line: Text) {
    if let Ok(line) = RawText::from_text(&line) {
        world.write_message(to_target(
            PacketTarget::SinglePlayer(PlayerSession::SERVER),
            system_chat(line),
        ));
    }
}

fn console_line(world: &World, message: &CommandChatEvent, delivery: &Delivery) -> Text {
    let Some(decoration) = world
        .get_resource::<CurrentRegistries>()
        .and_then(|registries| registries.registry::<ChatType>())
        .and_then(|registry| {
            registry
                .values()
                .get(usize::try_from(delivery.chat_type.0).ok()?)
        })
        .map(|chat_type| &chat_type.chat)
    else {
        return message.content.clone();
    };
    let arguments: Vec<Text> = decoration
        .parameters
        .iter()
        .map(|parameter| match parameter {
            ChatParameter::Sender => message.sender.name.clone(),
            ChatParameter::Target => delivery.target_name.clone().unwrap_or_default(),
            ChatParameter::Content => message.content.clone(),
        })
        .collect();
    Text::translate(decoration.translation_key.clone(), arguments)
}
