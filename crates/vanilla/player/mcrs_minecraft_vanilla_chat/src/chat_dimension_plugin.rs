use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketTarget, WallClock, illegal_characters, system_message,
    unexpected_last_seen,
};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{ClientChatMode, ClientInfoPlugin};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, player_display_name};
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChat;
use mcrs_minecraft_text::{Color, Style, Text, is_allowed_chat_character};
use tracing::warn;

use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::rl;

use crate::chat_event::{ChatEvent, ChatSender, Delivery, PlayerBody, send};
use crate::chat_session::handle_chat_session_update;
use crate::chat_type_id::chat_type_id;

#[derive(Clone)]
pub(crate) struct ChatDimensionPlugin;

impl Plugin for ChatDimensionPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_observer(handle_chat);
        app.add_observer(handle_chat_session_update);
    }
}

fn handle_chat(
    event: On<Received<ServerboundChat<'static>>>,
    sender_query: Query<(&GameProfile, Option<&ClientChatMode>, &Owner)>,
    clock: Res<WallClock>,
    registries: Option<Res<CurrentRegistries>>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    let Some(pkt) = event.packet() else {
        return;
    };
    let Ok((profile, chat_mode, owner)) = sender_query.get(event.entity) else {
        return;
    };
    let msg = pkt.message.0;
    if !pkt.last_seen_messages.has_no_signed_message() {
        packet_writer.write(unexpected_last_seen(owner.0));
        return;
    }
    if !msg.chars().all(is_allowed_chat_character) {
        packet_writer.write(illegal_characters(owner.0));
        return;
    }

    if chat_mode == Some(&ClientChatMode(ChatMode::Hidden)) {
        let disabled: Text =
            Text::translate("chat.disabled.options", vec![]).styled(Style::new().color(Color::RED));
        packet_writer.write(system_message(owner.0, &disabled));
        return;
    }

    let registries = registries.as_deref().map(|registries| &**registries);
    let Some(chat_type) = chat_type_id(registries, rl!("minecraft:chat")) else {
        warn!(player = %profile.username, "dropping a chat line: the registries hold no chat type minecraft:chat");
        return;
    };
    let chat = ChatEvent {
        player: Some(event.entity),
        sender: ChatSender {
            uuid: Some(profile.id),
            name: player_display_name(&profile.username, profile.id),
        },
        content: Text::plain(msg.to_owned()),
        body: Some(PlayerBody {
            text: msg.to_owned(),
            timestamp: clock.unix_millis,
        }),
        deliveries: vec![Delivery {
            recipient: PacketTarget::AllPlayers,
            chat_type,
            target_name: None,
        }],
        cancelled: false,
    };
    commands.queue(move |world: &mut World| send(world, chat));
}
