use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
#[cfg(not(target_family = "wasm"))]
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use mcrs_minecraft_chat_message::{Outgoing, Signing};
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_connection::PlayWriter;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_protocol::{Bounded, VarInt, WritePacket};
use mcrs_minecraft_protocol_field::player::MessageSignature;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChat, ServerboundChatCommand, ServerboundChatCommandSigned,
};

#[derive(Message, Clone, Debug)]
pub struct SendChat(pub Outgoing);

fn now_millis() -> u64 {
    #[cfg(not(target_family = "wasm"))]
    {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64)
    }
    #[cfg(target_family = "wasm")]
    {
        0
    }
}

fn salt() -> u64 {
    RandomState::new().build_hasher().finish()
}

const NOTHING_SEEN: MessageSignature = MessageSignature {
    offset: VarInt(0),
    acknowledged: [0; 3],
    checksum: 1,
};

#[cfg_attr(
    all(mcrs_lint, not(target_family = "wasm")),
    expect(
        mcrs::blocking_in_system,
        reason = "the chat packet carries the wall-clock timestamp in milliseconds that the protocol requires"
    )
)]
pub(crate) fn send_chat(
    mut sent: MessageReader<SendChat>,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
) {
    let Some(mut connection) = connection.and_then(|connection| connection.into_inner().writer())
    else {
        sent.clear();
        return;
    };
    for SendChat(outgoing) in sent.read() {
        send(&mut connection, outgoing);
    }
}

fn send(connection: &mut PlayWriter<'_>, send: &Outgoing) {
    match send {
        Outgoing::Chat(message) => connection.write_packet(&ServerboundChat {
            message: Bounded(message),
            timestamp: now_millis(),
            salt: salt(),
            signature: None,
            last_seen_messages: NOTHING_SEEN,
        }),
        Outgoing::Command {
            line,
            signing: Signing::Unsigned,
        } => connection.write_packet(&ServerboundChatCommand {
            command: Bounded(line),
        }),
        Outgoing::Command {
            line,
            signing: Signing::Signed,
        } => {
            connection.write_packet(&ServerboundChatCommandSigned {
                command: Bounded(line),
                timestamp: now_millis(),
                salt: salt(),
                argument_signatures: Vec::new(),
                last_seen_messages: NOTHING_SEEN,
            });
        }
    }
}
