use crate::command::commands::{OPERATOR, start};
use crate::host_app::PlayServer;
use crate::mock_connection;
use crate::support::{chats, reply};

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_shared::WallClockStart;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol::{Bounded, Decode, Packet, VarInt};
use mcrs_minecraft_protocol_field::player::{CommandArgumentSignature, MessageSignature};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommandSigned;
use mcrs_minecraft_text::{Color, IntoText, TextContent};

#[derive(Debug, PartialEq)]
enum Outcome {
    Runs,
    Refused(&'static str),
    Disconnected(&'static str),
}

const EMPTY: MessageSignature = MessageSignature {
    offset: VarInt(0),
    acknowledged: [0; 3],
    checksum: 1,
};

const ZERO_SIGNATURE: [u8; 256] = [0; 256];

const START: u64 = 1_000_000_000_000;

const fn last_seen(offset: i32, acknowledged: [u8; 3], checksum: u8) -> MessageSignature {
    MessageSignature {
        offset: VarInt(offset),
        acknowledged,
        checksum,
    }
}

const VALIDATION: &str = "multiplayer.disconnect.chat_validation_failed";
const CHARACTERS: &str = "multiplayer.disconnect.illegal_characters";
const SIGNATURE: &str = "chat.disabled.invalid_command_signature";

const CASES: [(&str, &str, MessageSignature, &[&str], u64, Outcome); 18] = [
    ("the empty list", "say hi", EMPTY, &[], 0, Outcome::Runs),
    (
        "CHAT-CHK-004: a timestamp one hour back",
        "say hi",
        EMPTY,
        &[],
        START - 3_600_000,
        Outcome::Runs,
    ),
    (
        "checksum 0",
        "say hi",
        last_seen(0, [0; 3], 0),
        &[],
        0,
        Outcome::Runs,
    ),
    (
        "an entry on the message",
        "say hi",
        EMPTY,
        &["message"],
        0,
        Outcome::Runs,
    ),
    (
        "offset 1",
        "say hi",
        last_seen(1, [0; 3], 1),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "offset -1",
        "say hi",
        last_seen(-1, [0; 3], 1),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "bit 0",
        "say hi",
        last_seen(0, [1, 0, 0], 1),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "bit 19",
        "say hi",
        last_seen(0, [0, 0, 0x08], 1),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "bit 20",
        "say hi",
        last_seen(0, [0, 0, 0x10], 1),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "checksum 2",
        "say hi",
        last_seen(0, [0; 3], 2),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "an entry with another name",
        "say hi",
        EMPTY,
        &["nope"],
        0,
        Outcome::Refused(SIGNATURE),
    ),
    (
        "an entry on the message, then one with another name",
        "say hi",
        EMPTY,
        &["message", "nope"],
        0,
        Outcome::Refused(SIGNATURE),
    ),
    (
        "an entry with another name, then one on the message",
        "say hi",
        EMPTY,
        &["nope", "message"],
        0,
        Outcome::Refused(SIGNATURE),
    ),
    (
        "an entry on a line with no message",
        "list",
        EMPTY,
        &["message"],
        0,
        Outcome::Refused(SIGNATURE),
    ),
    (
        "an entry on a line that does not parse",
        "say",
        EMPTY,
        &["message"],
        0,
        Outcome::Refused(SIGNATURE),
    ),
    (
        "an entry on an unknown command",
        "nocommand hi",
        EMPTY,
        &["message"],
        0,
        Outcome::Refused(SIGNATURE),
    ),
    (
        "both wrong",
        "say a\u{a7}b",
        last_seen(0, [0; 3], 2),
        &[],
        0,
        Outcome::Disconnected(VALIDATION),
    ),
    (
        "an illegal character",
        "say a\u{a7}b",
        EMPTY,
        &[],
        0,
        Outcome::Disconnected(CHARACTERS),
    ),
];

#[test]
fn chat_chk_001_a_signed_command_line_runs_only_after_the_checks_in_order() {
    use Outcome::{Disconnected, Refused, Runs};
    let mut client = SignedClient::join();
    for (case, line, last_seen_messages, entries, timestamp, expected) in CASES {
        let SignedRun { disconnect, sent } =
            client.send(line, last_seen_messages, entries, timestamp);
        if disconnect.is_some() {
            client = SignedClient::join();
        }
        let replies = chats(&sent);
        let refused = replies.contains(&reply(SIGNATURE).color(Color::RED));
        let runs = sent.iter().any(|packet| {
            matches!(
                packet,
                PacketPayload::PlayerChat(_) | PacketPayload::DisguisedChat(_)
            )
        });
        let found = match (disconnect, refused, runs) {
            (Some(reason), false, false) => Disconnected(
                [VALIDATION, CHARACTERS]
                    .into_iter()
                    .find(|key| *key == reason)
                    .unwrap_or_else(|| panic!("{case}: {reason}")),
            ),
            (None, true, false) => Refused(SIGNATURE),
            (None, false, true) => Runs,
            other => panic!("{case}: {other:?} {sent:?}"),
        };
        assert_eq!(found, expected, "{case}");
        for packet in &sent {
            if let PacketPayload::PlayerChat(chat) = packet {
                assert!(
                    (START..START + 60_000).contains(&chat.timestamp),
                    "{case}: the message has the wall clock of the server, not the time of the packet"
                );
            }
        }
    }
}

struct SignedRun {
    disconnect: Option<String>,
    sent: Vec<PacketPayload>,
}

struct SignedClient {
    server: PlayServer,
    op: Entity,
    outgoing: OutboundReceiver,
}

impl SignedClient {
    fn join() -> Self {
        let mut server = start();
        let (op, _) = server.join(OPERATOR, "Op");
        let (_, outgoing) = server.connect(op);
        server.app.insert_resource(WallClockStart::new(START));
        Self {
            server,
            op,
            outgoing,
        }
    }

    fn send(
        &mut self,
        line: &str,
        last_seen_messages: MessageSignature,
        entries: &[&str],
        timestamp: u64,
    ) -> SignedRun {
        let argument_signatures = entries
            .iter()
            .map(|name| CommandArgumentSignature {
                argument_name: Bounded(*name),
                signature: &ZERO_SIGNATURE,
            })
            .collect();
        let sent = self.server.send(
            self.op,
            &ServerboundChatCommandSigned {
                command: Bounded(line),
                timestamp,
                salt: 0,
                argument_signatures,
                last_seen_messages,
            },
        );
        let disconnect = mock_connection::received_frames(&mut self.outgoing)
            .iter()
            .filter(|frame| frame.id == ClientboundDisconnect::ID)
            .map(|frame| {
                let reason = ClientboundDisconnect::decode(&mut &frame.body[..])
                    .unwrap()
                    .reason;
                match &reason.content {
                    TextContent::Translate { translate, .. } => translate.to_string(),
                    other => panic!("{line}: {other:?}"),
                }
            })
            .last();
        SignedRun { disconnect, sent }
    }
}
