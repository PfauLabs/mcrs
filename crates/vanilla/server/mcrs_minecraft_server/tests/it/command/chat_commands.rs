use crate::command::commands::{OPERATOR, start};
use crate::mock_connection;
use crate::support::{chats, reply};

use bytes::BytesMut;
use mcrs_minecraft_engine_bridge::SessionConnection;
use mcrs_minecraft_engine_bus::{PacketPayload, WallClock};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol::{
    Bounded, CompressionThreshold, Decode, Packet, PacketDecoder, VarInt,
};
use mcrs_minecraft_protocol_field::player::{CommandArgumentSignature, MessageSignature};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommandSigned;
use mcrs_minecraft_text::{Color, IntoText, TextContent};
use std::time::{SystemTime, UNIX_EPOCH};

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

fn last_seen(offset: i32, acknowledged: [u8; 3], checksum: u8) -> MessageSignature {
    MessageSignature {
        offset: VarInt(offset),
        acknowledged,
        checksum,
    }
}

#[test]
fn chat_chk_001_a_signed_command_line_runs_only_after_the_checks_in_order() {
    use Outcome::{Disconnected, Refused, Runs};
    const VALIDATION: &str = "multiplayer.disconnect.chat_validation_failed";
    const CHARACTERS: &str = "multiplayer.disconnect.illegal_characters";
    const SIGNATURE: &str = "chat.disabled.invalid_command_signature";
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let hour_back = u64::try_from(now.as_millis()).unwrap() - 3_600_000;
    let cases: [(&str, &str, MessageSignature, &[&str], u64, Outcome); 16] = [
        ("the empty list", "say hi", EMPTY, &[], 0, Runs),
        (
            "CHAT-CHK-004: a timestamp one hour back",
            "say hi",
            EMPTY,
            &[],
            hour_back,
            Runs,
        ),
        (
            "checksum 0",
            "say hi",
            last_seen(0, [0; 3], 0),
            &[],
            0,
            Runs,
        ),
        (
            "an entry on the message",
            "say hi",
            EMPTY,
            &["message"],
            0,
            Runs,
        ),
        (
            "offset 1",
            "say hi",
            last_seen(1, [0; 3], 1),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "offset -1",
            "say hi",
            last_seen(-1, [0; 3], 1),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "bit 0",
            "say hi",
            last_seen(0, [1, 0, 0], 1),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "bit 19",
            "say hi",
            last_seen(0, [0, 0, 0x08], 1),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "bit 20",
            "say hi",
            last_seen(0, [0, 0, 0x10], 1),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "checksum 2",
            "say hi",
            last_seen(0, [0; 3], 2),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "an entry with another name",
            "say hi",
            EMPTY,
            &["nope"],
            0,
            Refused(SIGNATURE),
        ),
        (
            "an entry on the message, then one with another name",
            "say hi",
            EMPTY,
            &["message", "nope"],
            0,
            Refused(SIGNATURE),
        ),
        (
            "an entry with another name, then one on the message",
            "say hi",
            EMPTY,
            &["nope", "message"],
            0,
            Refused(SIGNATURE),
        ),
        (
            "an entry on a line with no message",
            "list",
            EMPTY,
            &["message"],
            0,
            Refused(SIGNATURE),
        ),
        (
            "both wrong",
            "say a\u{a7}b",
            last_seen(0, [0; 3], 2),
            &[],
            0,
            Disconnected(VALIDATION),
        ),
        (
            "an illegal character",
            "say a\u{a7}b",
            EMPTY,
            &[],
            0,
            Disconnected(CHARACTERS),
        ),
    ];
    for (case, line, last_seen_messages, entries, timestamp, expected) in cases {
        let mut server = start();
        let (op, _) = server.join(OPERATOR, "Op");
        let connection = server
            .app
            .world()
            .get::<SessionConnection>(op)
            .unwrap()
            .entity();
        let (raw, mut outgoing) = mock_connection::make_mock_raw_connection();
        server
            .app
            .world_mut()
            .entity_mut(connection)
            .insert(ServerSideConnection { raw: Box::new(raw) });
        let argument_signatures = entries
            .iter()
            .map(|name| CommandArgumentSignature {
                argument_name: Bounded(*name),
                signature: &ZERO_SIGNATURE,
            })
            .collect();
        let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let sent = server.send(
            op,
            &ServerboundChatCommandSigned {
                command: Bounded(line),
                timestamp,
                salt: 0,
                argument_signatures,
                last_seen_messages,
            },
        );

        let mut decoder = PacketDecoder::new();
        while let Ok(blob) = outgoing.try_recv() {
            decoder.queue_bytes(BytesMut::from(&blob[..]));
        }
        let mut disconnect = None;
        while let Some(frame) = decoder
            .try_next_packet(CompressionThreshold::default())
            .unwrap()
        {
            if frame.id == ClientboundDisconnect::ID {
                let reason = ClientboundDisconnect::decode(&mut &frame.body[..])
                    .unwrap()
                    .reason;
                disconnect = match &reason.content {
                    TextContent::Translate { translate, .. } => Some(translate.to_string()),
                    other => panic!("{case}: {other:?}"),
                };
            }
        }
        let replies = chats(&sent);
        let refused = replies.contains(&reply(SIGNATURE).color(Color::RED));
        let runs = !refused && !replies.is_empty()
            || sent.iter().any(|packet| {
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
        let after = server.app.world().resource::<WallClock>().unix_millis;
        for packet in &sent {
            if let PacketPayload::PlayerChat(chat) = packet {
                assert!(
                    (before.as_millis()..=u128::from(after)).contains(&u128::from(chat.timestamp)),
                    "{case}: the message has the wall clock of the server, not the time of the packet"
                );
            }
        }
    }
}
