use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketPayload, PacketTarget, UnsignedPlayerChat, WallClock,
    system_message, to_target,
};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{ClientInfo, ClientInfoPlugin};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_shared::{GameProfile, player_display_name};
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChat;
use mcrs_minecraft_text::{Color, IntoText, RawText, Text, is_allowed_chat_character};
use tracing::{info, warn};

use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::rl;

use crate::command_chat::is_plain;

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
        packet_writer.write_batch(system_message(owner.0, &disabled));
        return;
    }

    let body = msg.to_string();
    let mut chat_event = PlayerChatEvent {
        player: event.entity,
        text: body.clone().into_text(),
        cancelled: false,
    };

    let username = profile.username.clone();
    let uuid = profile.id;
    commands.queue(move |world: &mut World| {
        world.trigger_ref(&mut chat_event);
        if chat_event.cancelled {
            return;
        }
        let Some(timestamp) = world.get_resource::<WallClock>().map(|clock| clock.unix_millis)
        else {
            warn!(player = %username, "dropping a chat line: the dimension has no wall clock");
            return;
        };
        let Some(chat_type) = world
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| registries.registry::<ChatType>())
            .and_then(|registry| registry.by_name(rl!("minecraft:chat")))
            .map(|id| ChatTypeId(u32::from(id.number())))
        else {
            warn!(player = %username, "dropping a chat line: the registries hold no chat type minecraft:chat");
            return;
        };
        let unsigned_content = if is_plain(&chat_event.text, &body) {
            None
        } else {
            match RawText::from_text(&chat_event.text) {
                Ok(content) => Some(content),
                Err(err) => {
                    warn!(player = %username, "dropping a chat line that does not encode: {err:?}");
                    return;
                }
            }
        };
        let sender_name = match RawText::from_text(&player_display_name(&username, uuid)) {
            Ok(name) => name,
            Err(err) => {
                warn!(player = %username, "dropping a chat line whose sender name does not encode: {err:?}");
                return;
            }
        };
        world.write_message(to_target(
            PacketTarget::AllPlayers,
            PacketPayload::PlayerChat(UnsignedPlayerChat {
                sender: uuid,
                content: body,
                timestamp,
                unsigned_content,
                chat_type,
                sender_name,
                target_name: None,
            }),
        ));
    });
}
