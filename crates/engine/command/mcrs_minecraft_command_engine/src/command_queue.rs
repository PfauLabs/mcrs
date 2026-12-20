use bevy_ecs::prelude::{Commands, Entity, On, Query, ResMut};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::player::MessageSignature;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChatCommand, ServerboundChatCommandSigned, ServerboundCommandSuggestion,
};
use mcrs_minecraft_text::Text;

#[derive(Resource, Default)]
pub(crate) struct CommandQueue {
    pub(crate) lines: Vec<QueuedLine>,
    pub(crate) suggestions: Vec<QueuedSuggestion>,
    pub(crate) spare: Vec<String>,
    pub(crate) spare_arguments: Vec<Vec<String>>,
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

    pub(crate) fn recycle_arguments(&mut self, mut arguments: Vec<String>) {
        self.spare.append(&mut arguments);
        self.spare_arguments.push(arguments);
    }
}

pub(crate) struct QueuedLine {
    pub(crate) player: PlayerSession,
    pub(crate) line: String,
    pub(crate) packet: LinePacket,
}

pub(crate) enum LinePacket {
    Command,
    Signed(SignedLine),
}

pub(crate) struct SignedLine {
    pub(crate) signed_arguments: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SignedRefusal {
    LastSeen,
    Characters,
}

impl SignedRefusal {
    fn reason(self) -> Text {
        let key = match self {
            Self::LastSeen => "multiplayer.disconnect.chat_validation_failed",
            Self::Characters => "multiplayer.disconnect.illegal_characters",
        };
        Text::translate(key, vec![])
    }
}

fn no_signed_message_seen(last_seen: &MessageSignature) -> bool {
    last_seen.offset.0 == 0 && last_seen.acknowledged == [0; 3] && last_seen.checksum <= 1
}

fn check_signed(packet: &ServerboundChatCommandSigned<'_>) -> Result<(), SignedRefusal> {
    if !no_signed_message_seen(&packet.last_seen_messages) {
        return Err(SignedRefusal::LastSeen);
    }
    if !allowed(packet.command.0) {
        return Err(SignedRefusal::Characters);
    }
    Ok(())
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

pub(crate) fn reject_illegal_command_line(
    event: On<Received<ServerboundChatCommand<'static>>>,
    mut connections: Query<&mut ServerSideConnection>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if allowed(packet.command.0) {
        return;
    }
    kick(
        connections.reborrow(),
        commands.reborrow(),
        event.entity,
        SignedRefusal::Characters,
    );
}

fn kick(
    mut connections: Query<&mut ServerSideConnection>,
    mut commands: Commands,
    entity: Entity,
    refusal: SignedRefusal,
) {
    let Ok(mut connection) = connections.get_mut(entity) else {
        return;
    };
    connection.kick(refusal.reason());
    commands.entity(entity).remove::<ServerSideConnection>();
}

pub(crate) fn reject_invalid_signed_command(
    event: On<Received<ServerboundChatCommandSigned<'static>>>,
    mut connections: Query<&mut ServerSideConnection>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Err(refusal) = check_signed(&packet) else {
        return;
    };
    kick(
        connections.reborrow(),
        commands.reborrow(),
        event.entity,
        refusal,
    );
}

pub(crate) fn queue_command_line(
    event: On<Received<ServerboundChatCommand<'static>>>,
    players: Query<&Owner>,
    mut queue: ResMut<CommandQueue>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let line = packet.command.0;
    let Ok(&Owner(player)) = players.get(event.entity) else {
        return;
    };
    if !allowed(line) {
        return;
    }
    queue.push_line(player, line, LinePacket::Command);
}

pub(crate) fn queue_signed_command_line(
    event: On<Received<ServerboundChatCommandSigned<'static>>>,
    players: Query<&Owner>,
    mut queue: ResMut<CommandQueue>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Ok(&Owner(player)) = players.get(event.entity) else {
        return;
    };
    if check_signed(&packet).is_err() {
        return;
    }
    let mut signed_arguments = queue.spare_arguments.pop().unwrap_or_default();
    for entry in &packet.argument_signatures {
        let mut name = queue.spare.pop().unwrap_or_default();
        name.clear();
        name.push_str(entry.argument_name.0);
        signed_arguments.push(name);
    }
    let signed = SignedLine { signed_arguments };
    queue.push_line(player, packet.command.0, LinePacket::Signed(signed));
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
