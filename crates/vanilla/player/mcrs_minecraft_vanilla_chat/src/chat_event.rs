use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{
    DisguisedLine, OutboundPlayerPacket, PacketPayload, PacketTarget, UnsignedPlayerChat, to_target,
};
use mcrs_minecraft_engine_shared::HiddenBy;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_text::Text;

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

#[derive(Clone)]
enum Said {
    Signed {
        sender: Uuid,
        body: PlayerBody,
        unsigned_content: Option<Text>,
    },
    Disguised(Text),
}

#[derive(Clone)]
struct Line {
    said: Said,
    sender_name: Text,
}

impl Line {
    fn delivered(self, delivery: Delivery) -> OutboundPlayerPacket {
        let Delivery {
            recipient,
            chat_type,
            target_name,
        } = delivery;
        let sender_name = self.sender_name;
        let payload = match self.said {
            Said::Signed {
                sender,
                body,
                unsigned_content,
            } => PacketPayload::PlayerChat(Box::new(UnsignedPlayerChat {
                sender,
                content: body.text,
                timestamp: body.timestamp,
                unsigned_content,
                chat_type,
                sender_name,
                target_name,
            })),
            Said::Disguised(message) => PacketPayload::DisguisedChat(Box::new(DisguisedLine {
                message,
                chat_type,
                sender_name,
                target_name,
            })),
        };
        to_target(recipient, payload)
    }
}

pub(crate) fn send(world: &mut World, mut message: ChatEvent) {
    world.trigger_ref(&mut message);
    if message.cancelled {
        return;
    }
    let unlisted = message
        .player
        .and_then(|player| world.get::<HiddenBy>(player))
        .is_some_and(HiddenBy::hides_row);
    let ChatEvent {
        sender,
        content,
        body,
        mut deliveries,
        ..
    } = message;
    let Some(last) = deliveries.pop() else {
        return;
    };
    let said = match body.filter(|_| !unlisted).zip(sender.uuid) {
        Some((body, uuid)) => {
            let plain = content.collapse_to_string() == Some(body.text.as_str());
            Said::Signed {
                sender: uuid,
                body,
                unsigned_content: (!plain).then_some(content),
            }
        }
        None => Said::Disguised(content),
    };
    let line = Line {
        said,
        sender_name: sender.name,
    };
    for delivery in deliveries {
        world.write_message(line.clone().delivered(delivery));
    }
    world.write_message(line.delivered(last));
}
