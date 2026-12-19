use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, system_chat, to_target};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{ClientInfo, ClientInfoPlugin};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChat;
use mcrs_minecraft_text::{Color, IntoText, RawText, Text, is_allowed_chat_character};
use tracing::{info, warn};

use crate::command_chat::to_console_broadcast;

#[derive(Clone, Copy, Debug, Default)]
pub struct ChatPlugin;

#[derive(Event, Debug)]
pub struct PlayerChatEvent {
    pub player: Entity,
    pub text: Text,
    pub cancelled: bool,
}

impl Plugin for ChatPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_observer(handle_chat);
    }
}

fn handle_chat(
    event: On<Received<ServerboundChat<'static>>>,
    sender_query: Query<(&GameProfile, Option<&ClientInfo>, &Owner)>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    let Some(pkt) = event.packet() else {
        return;
    };
    let Ok((profile, info, owner)) = sender_query.get(event.entity) else {
        return;
    };
    let msg = pkt.message;
    if !msg.chars().all(is_allowed_chat_character) {
        info!(
            player = %profile.username,
            "dropping chat message with illegal characters"
        );
        return;
    }

    if info.is_some_and(|info| info.chat_mode == ChatMode::Hidden) {
        let disabled: Text = Text::translate("chat.disabled.options", vec![]).color(Color::RED);
        if let Ok(disabled) = RawText::from_text(&disabled) {
            packet_writer.write(mcrs_minecraft_engine_bus::to(
                owner.0,
                system_chat(disabled),
            ));
        }
        return;
    }

    let text = msg.to_string().into_text();

    let mut chat_event = PlayerChatEvent {
        player: event.entity,
        text,
        cancelled: false,
    };

    let username = profile.username.clone();
    commands.queue(move |world: &mut World| {
        world.trigger_ref(&mut chat_event);
        if chat_event.cancelled {
            return;
        }
        let text: Text = Text::translate(
            "chat.type.text",
            vec![username.clone().into_text(), chat_event.text],
        );

        let packet = match RawText::from_text(&text) {
            Ok(packet) => packet,
            Err(err) => {
                warn!(player = %username, "dropping a chat line that does not encode: {err:?}");
                return;
            }
        };

        world.write_message(to_target(PacketTarget::AllPlayers, system_chat(packet)));
        to_console_broadcast(world, text);
    });
}
