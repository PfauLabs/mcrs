use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget, UnsignedPlayerChat};
use mcrs_minecraft_engine_shared::{UnlistedPlayer, WallClockStart};
use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_item::{ItemHoverMap, Text};
use mcrs_minecraft_profile_key::ServicesKeys;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::player::{ChatSession, MessageSignature};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChat, ServerboundChatSessionUpdate,
};
use mcrs_minecraft_registries::{CurrentRegistries, Named};
use mcrs_minecraft_text::{IntoText, TextContent};
use rsa::pkcs8::EncodePublicKey;
use rsa::{Pkcs1v15Sign, PrivateKey};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::sync::LazyLock;

use crate::host_app::{self, PlayServer};
use crate::mock_connection;
use crate::support::client_information;
use bevy_ecs::prelude::{Commands, Entity, On, Resource};
use mcrs_minecraft_vanilla_chat::{ChatEvent, ChatPlugin};

pub fn line(message: &str) -> ServerboundChat<'_> {
    ServerboundChat {
        message: Bounded(message),
        timestamp: 0,
        salt: 0,
        signature: None,
        last_seen_messages: MessageSignature {
            offset: VarInt(0),
            acknowledged: [0; 3],
            checksum: 0,
        },
    }
}

const START: u64 = 1_000_000_000_000;

fn chat_app() -> bevy_app::App {
    let mut app = host_app::make_host_app();
    app.add_plugins(ChatPlugin::default());
    app.insert_resource(WallClockStart::new(START));
    app
}

fn broadcasts(
    sent: &[mcrs_minecraft_engine_bus::OutboundPlayerPacket],
) -> Vec<&UnsignedPlayerChat> {
    sent.iter()
        .filter(|packet| matches!(packet.target, PacketTarget::AllPlayers))
        .filter_map(|packet| match &packet.data {
            PacketPayload::PlayerChat(chat) => Some(chat),
            _ => None,
        })
        .collect()
}

fn key(text: &Text<Named>) -> Option<&str> {
    match &text.content {
        TextContent::Translate { translate, .. } => Some(translate),
        _ => None,
    }
}

#[test]
fn an_observer_that_cancels_a_chat_line_stops_its_broadcast() {
    fn cancel(mut event: On<ChatEvent>) {
        event.cancelled = true;
    }
    let mut server = PlayServer::start(chat_app(), &[], 0);
    let (sender, _) = server.join(Uuid::from_u128(1), "Sender");
    let dim = server.dim;
    server.world_in(dim).add_observer(cancel);
    server.queue(sender, &line("hello"));

    let sent = server.ticks_all(2);

    assert!(broadcasts(&sent).is_empty());
}

#[test]
fn a_chat_line_of_an_unlisted_player_names_no_profile() {
    let mut server = PlayServer::start(chat_app(), &[], 0);
    let (sender, _) = server.join(Uuid::from_u128(1), "Sender");
    let player = server.player(sender);
    server.world().entity_mut(player).insert(UnlistedPlayer);
    server.queue(sender, &line("hello"));

    let sent = server.ticks_all(2);

    assert!(broadcasts(&sent).is_empty());
    let heard: Vec<Text<Named>> = sent
        .iter()
        .filter_map(|packet| match &packet.data {
            PacketPayload::DisguisedChat(chat) => {
                Some(chat.message.to_text().unwrap().map(&ItemHoverMap).unwrap())
            }
            _ => None,
        })
        .collect();
    assert_eq!(heard, ["hello".to_owned().into_text()]);
}

#[test]
fn an_observer_that_replaces_a_chat_line_changes_its_broadcast() {
    #[derive(Resource)]
    struct Speaker(Option<Entity>);
    fn censor(mut event: On<ChatEvent>, mut commands: Commands) {
        commands.insert_resource(Speaker(event.player));
        event.content = "***".to_owned().into_text();
    }
    let mut server = PlayServer::start(chat_app(), &[], 0);
    let (sender, _) = server.join(Uuid::from_u128(1), "Sender");
    server.world().add_observer(censor);
    server.queue(sender, &line("hello"));

    let sent = server.ticks_all(2);

    let heard: Vec<(&str, Option<Text<Named>>)> = broadcasts(&sent)
        .into_iter()
        .map(|chat| {
            let shown = chat
                .unsigned_content
                .as_ref()
                .map(|content| content.to_text().unwrap().map(&ItemHoverMap).unwrap());
            (chat.content.as_str(), shown)
        })
        .collect();
    assert_eq!(heard, [("hello", Some("***".to_owned().into_text()))]);
    let player = server.player(sender);
    assert_eq!(server.world().resource::<Speaker>().0, Some(player));
}

#[test]
fn chat_lines_are_broadcast_or_refused_as_unsigned_player_chat() {
    let mut server = PlayServer::start(chat_app(), &[], 0);
    lines_reach_everyone_unless_rejected_or_hidden(&mut server);
    a_line_without_a_chat_session_matches_the_vanilla_record(&mut server);
}

fn lines_reach_everyone_unless_rejected_or_hidden(server: &mut PlayServer) {
    let cases = [
        ("a plain line", ChatMode::Enabled, "hello", true, None),
        (
            "an illegal character",
            ChatMode::Enabled,
            "a\u{a7}b",
            false,
            Some("multiplayer.disconnect.illegal_characters"),
        ),
        (
            "a control character",
            ChatMode::Enabled,
            "a\u{7}b",
            false,
            Some("multiplayer.disconnect.illegal_characters"),
        ),
        (
            "hidden chat",
            ChatMode::Hidden,
            "hello",
            false,
            Some("chat.disabled.options"),
        ),
    ];
    for (id, (case, mode, message, broadcast, reply)) in (1..).zip(cases) {
        let (sender, _) = server.join(Uuid::from_u128(id), &format!("Sender{id}"));
        let (_, mut outgoing) = server.connect(sender);
        let session = server.session_of(sender);
        server.queue(sender, &client_information(2, mode));
        server.queue(sender, &line(message));
        let sent = server.ticks_all(2);

        let heard: Vec<(&str, bool)> = broadcasts(&sent)
            .into_iter()
            .map(|chat| (chat.content.as_str(), chat.unsigned_content.is_some()))
            .collect();
        if broadcast {
            assert_eq!(heard, [(message, false)], "{case}");
        } else {
            assert!(heard.is_empty(), "{case}: {heard:?}");
        }

        let told: Vec<String> = sent
            .iter()
            .filter(|packet| matches!(packet.target, PacketTarget::SinglePlayer(target) if Some(target) == session))
            .filter_map(|packet| match &packet.data {
                PacketPayload::SystemChat(chat) => key(&chat.content.to_text().unwrap().map(&ItemHoverMap).unwrap()).map(str::to_owned),
                _ => None,
            })
            .chain(mock_connection::disconnect_key(&mut outgoing))
            .collect();
        assert_eq!(told, reply.into_iter().collect::<Vec<_>>(), "{case}");
    }
}

fn a_line_without_a_chat_session_matches_the_vanilla_record(server: &mut PlayServer) {
    let record: Value = serde_json::from_str(
        include_str!(
            "../../../../../../../tools/vanilla-server/experiments/chat-command-checks/record/vanilla.jsonl"
        )
        .lines()
        .nth(42)
        .unwrap(),
    )
    .unwrap();
    assert_eq!(record["packet"], "player_chat");
    let uuid = Uuid::parse_str(record["sender"].as_str().unwrap()).unwrap();
    let name = record["sender_name"]["text"].as_str().unwrap();
    let content = record["content"].as_str().unwrap();
    let (sender, _) = server.join(uuid, name);
    server.queue(sender, &line(content));

    let sent = server.ticks_all(2);

    let [chat] = broadcasts(&sent)[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(chat.sender, uuid);
    assert_eq!(chat.content, content);
    assert_eq!(record["unsigned_content"], Value::Null);
    assert!(chat.unsigned_content.is_none());
    assert_eq!(record["target_name"], Value::Null);
    assert!(chat.target_name.is_none());
    assert!((START..START + 60_000).contains(&chat.timestamp));
    let chat_type = server
        .app
        .world()
        .resource::<CurrentRegistries>()
        .registry::<ChatType>()
        .unwrap()
        .by_name(mcrs_minecraft_resource::rl!("minecraft:chat"))
        .unwrap();
    assert_eq!(record["chat_type"]["name"], "minecraft:chat");
    assert_eq!(chat.chat_type.0, u32::from(chat_type.number()));
    let sender_name = serde_json::to_value(chat.sender_name.to_text().unwrap()).unwrap();
    for field in ["text", "insertion", "click_event"] {
        assert_eq!(sender_name[field], record["sender_name"][field], "{field}");
    }
    for field in ["action", "id"] {
        assert_eq!(
            sender_name["hover_event"][field], record["sender_name"]["hover_event"][field],
            "{field}"
        );
    }
}

struct SigningKeys {
    services: PrivateKey,
    services_der: Vec<u8>,
    profile_der: Vec<u8>,
}

static SIGNING_KEYS: LazyLock<SigningKeys> = LazyLock::new(|| {
    let key_pair = || {
        let private = PrivateKey::new(&mut rand::rng(), 1024).unwrap();
        let der = private.to_public_key().to_public_key_der().unwrap();
        (private, der.into_vec())
    };
    let (services, services_der) = key_pair();
    SigningKeys {
        services,
        services_der,
        profile_der: key_pair().1,
    }
});

#[derive(Clone)]
struct SentSession {
    expires_at: i64,
    public_key: Vec<u8>,
    key_signature: Vec<u8>,
}

fn signed_session(player: Uuid, expires_at: i64) -> SentSession {
    let keys = &*SIGNING_KEYS;
    let mut payload = player.into_bytes().to_vec();
    payload.extend_from_slice(&expires_at.to_be_bytes());
    payload.extend_from_slice(&keys.profile_der);
    SentSession {
        expires_at,
        public_key: keys.profile_der.clone(),
        key_signature: keys
            .services
            .sign(Pkcs1v15Sign::new::<Sha1>(), &Sha1::digest(&payload))
            .unwrap(),
    }
}

#[test]
fn a_chat_session_update_is_checked_against_the_services_keys_and_the_held_session() {
    const PLAYER: Uuid = Uuid::from_u128(1);
    const EXPIRY: i64 = 2_000_000_000_000;
    let valid = signed_session(PLAYER, EXPIRY);
    let mut forged = valid.clone();
    forged.key_signature[0] ^= 1;
    let empty_key = SentSession {
        public_key: Vec::new(),
        ..valid.clone()
    };
    let cases = [
        ("a valid session", true, vec![valid.clone()], None),
        (
            "a bad key signature",
            true,
            vec![forged.clone()],
            Some("multiplayer.disconnect.invalid_public_key_signature"),
        ),
        (
            "a public key of 0 bytes",
            true,
            vec![empty_key],
            Some("disconnect.genericReason"),
        ),
        (
            "an earlier expiry",
            true,
            vec![valid.clone(), signed_session(PLAYER, EXPIRY - 1)],
            Some("multiplayer.disconnect.expired_public_key"),
        ),
        (
            "a repeat of the session",
            true,
            vec![valid.clone(), valid.clone()],
            None,
        ),
        ("no services keys", false, vec![forged], None),
    ];
    for (case, services, updates, reply) in cases {
        let mut app = chat_app();
        if services {
            app.insert_resource(ServicesKeys::from_der([&SIGNING_KEYS.services_der]));
        }
        let mut server = PlayServer::start(app, &[], 0);
        let (sender, _) = server.join(PLAYER, "Sender");
        let (_, mut outgoing) = server.connect(sender);
        for (sent_before, update) in updates.iter().enumerate() {
            if sent_before > 0 {
                server
                    .world()
                    .insert_resource(ServicesKeys::from_der([&update.public_key]));
            }
            server.queue(
                sender,
                &ServerboundChatSessionUpdate(ChatSession {
                    session_id: Uuid::from_u128(2),
                    expires_at: update.expires_at,
                    public_key: Bounded(&update.public_key),
                    key_signature: Bounded(&update.key_signature),
                }),
            );
            server.ticks_all(2);
        }

        assert_eq!(
            mock_connection::disconnect_key(&mut outgoing).as_deref(),
            reply,
            "{case}"
        );
        if reply.is_none() {
            server.queue(sender, &line("hello"));
            let sent = server.ticks_all(2);
            let heard: Vec<(&str, bool)> = broadcasts(&sent)
                .into_iter()
                .map(|chat| (chat.content.as_str(), chat.unsigned_content.is_some()))
                .collect();
            assert_eq!(heard, [("hello", false)], "{case}");
        }
    }
}
