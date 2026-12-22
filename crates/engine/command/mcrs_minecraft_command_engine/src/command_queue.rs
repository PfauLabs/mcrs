use bevy_ecs::prelude::{MessageWriter, On, Query, ResMut};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, illegal_characters, unexpected_last_seen};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChatCommand, ServerboundChatCommandSigned, ServerboundCommandSuggestion,
};

#[derive(Resource, Default)]
pub(crate) struct CommandQueue {
    pub(crate) lines: Vec<QueuedLine>,
    pub(crate) suggestions: Vec<QueuedSuggestion>,
    pub(crate) spare: Vec<String>,
}

impl CommandQueue {
    pub(crate) fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.suggestions.is_empty()
    }

    fn push_line(&mut self, player: PlayerSession, line: &str, packet: LinePacket) {
        let mut owned = self.spare.pop().unwrap_or_default();
        owned.clear();
        owned.push_str(line);
        self.lines.push(QueuedLine {
            player,
            line: owned,
            packet,
        });
    }
}

pub(crate) struct QueuedLine {
    pub(crate) player: PlayerSession,
    pub(crate) line: String,
    pub(crate) packet: LinePacket,
}

pub(crate) enum LinePacket {
    Command,
    Signed(Vec<String>),
}

pub(crate) struct QueuedSuggestion {
    pub(crate) player: PlayerSession,
    pub(crate) id: VarInt,
    pub(crate) text: String,
}

fn allowed(line: &str) -> bool {
    line.chars()
        .all(mcrs_minecraft_text::is_allowed_chat_character)
}

pub(crate) fn queue_command_line(
    event: On<Received<ServerboundChatCommand<'static>>>,
    players: Query<&Owner>,
    mut queue: ResMut<CommandQueue>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let line = packet.command.0;
    let Ok(&Owner(player)) = players.get(event.entity) else {
        return;
    };
    if !allowed(line) {
        packets.write(illegal_characters(player));
        return;
    }
    queue.push_line(player, line, LinePacket::Command);
}

pub(crate) fn queue_signed_command_line(
    event: On<Received<ServerboundChatCommandSigned<'static>>>,
    players: Query<&Owner>,
    mut queue: ResMut<CommandQueue>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok(&Owner(player)) = players.get(event.entity) else {
        return;
    };
    if !packet.last_seen_messages.has_no_signed_message() {
        packets.write(unexpected_last_seen(player));
        return;
    }
    if !allowed(packet.command.0) {
        packets.write(illegal_characters(player));
        return;
    }
    let signed_arguments = packet
        .argument_signatures
        .iter()
        .map(|entry| entry.argument_name.0.to_owned())
        .collect();
    queue.push_line(
        player,
        packet.command.0,
        LinePacket::Signed(signed_arguments),
    );
}

pub(crate) fn queue_suggestion_request(
    event: On<Received<ServerboundCommandSuggestion<'static>>>,
    players: Query<&Owner>,
    mut queue: ResMut<CommandQueue>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok(&Owner(player)) = players.get(event.entity) else {
        return;
    };
    let text = packet.text.0;
    match queue
        .suggestions
        .iter_mut()
        .find(|request| request.player == player)
    {
        Some(request) => {
            request.id = packet.id;
            request.text.clear();
            request.text.push_str(text);
        }
        None => queue.suggestions.push(QueuedSuggestion {
            player,
            id: packet.id,
            text: text.to_owned(),
        }),
    }
}
