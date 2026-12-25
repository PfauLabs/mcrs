use bevy_ecs::prelude::*;
use mcrs_minecraft_command_effects::Worlds;
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget, UnsignedPlayerChat, to_target};
use mcrs_minecraft_engine_shared::HiddenBy;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDisguisedChat;
use mcrs_minecraft_text::{RawText, Text};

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
pub struct Delivery {
    pub recipient: PacketTarget,
    pub chat_type: ChatTypeId,
    pub target_name: Option<Text>,
}

#[derive(Event, Clone, Debug)]
pub struct ChatEvent {
    pub player: Option<Entity>,
    pub sender: ChatSender,
    pub content: Text,
    pub body: Option<PlayerBody>,
    pub deliveries: Vec<Delivery>,
    pub cancelled: bool,
}

pub(crate) fn apply(worlds: &mut Worlds, message: ChatEvent) {
    send(worlds.world_mut(), message);
}

pub(crate) fn send(world: &mut World, mut message: ChatEvent) {
    world.trigger_ref(&mut message);
    if message.cancelled {
        return;
    }
    let (Ok(content), Ok(sender_name)) = (
        RawText::from_text(&message.content),
        RawText::from_text(&message.sender.name),
    ) else {
        tracing::warn!("a chat message does not encode; it is dropped");
        return;
    };
    let unlisted = message
        .player
        .and_then(|player| world.get::<HiddenBy>(player))
        .is_some_and(HiddenBy::hides_row);
    let player_body = message
        .body
        .as_ref()
        .filter(|_| !unlisted)
        .zip(message.sender.uuid)
        .map(|(body, uuid)| {
            let plain = message.content.collapse_to_string() == Some(body.text.as_str());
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
        let payload = match &player_body {
            Some((body, uuid, unsigned_content)) => {
                PacketPayload::PlayerChat(Box::new(UnsignedPlayerChat {
                    sender: *uuid,
                    content: body.text.clone(),
                    timestamp: body.timestamp,
                    unsigned_content: unsigned_content.clone(),
                    chat_type: delivery.chat_type,
                    sender_name: sender_name.clone(),
                    target_name,
                }))
            }
            None => PacketPayload::DisguisedChat(ClientboundDisguisedChat {
                message: content.clone(),
                chat_type: delivery.chat_type,
                sender_name: sender_name.clone(),
                target_name,
            }),
        };
        world.write_message(to_target(delivery.recipient.clone(), payload));
    }
}
