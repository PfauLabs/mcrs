use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget, UnsignedPlayerChat};
use mcrs_minecraft_engine_shared::{Unlisted, WallClockStart};
use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_item::{ItemHoverMap, Text};
use mcrs_minecraft_profile_key::{ProfilePublicKey, ServicesKeys};
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::player::{ChatSession, MessageSignature};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChat, ServerboundChatSessionUpdate,
};
use mcrs_minecraft_registries::{CurrentRegistries, Named};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_wire::Bounded;
use mcrs_minecraft_wire::VarInt;
use serde::Deserialize;
use serde_json::Value;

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
    app.add_plugins(ChatPlugin);
    app.insert_resource(WallClockStart::new(START));
    app
}

fn broadcasts(
    sent: &[mcrs_minecraft_engine_bus::OutboundPlayerPacket],
) -> Vec<&UnsignedPlayerChat> {
    sent.iter()
        .filter(|packet| matches!(packet.target, PacketTarget::AllPlayers))
        .filter_map(|packet| match &packet.data {
            PacketPayload::PlayerChat(chat) => Some(&**chat),
            _ => None,
        })
        .collect()
}

fn heard(sent: &[mcrs_minecraft_engine_bus::OutboundPlayerPacket]) -> Vec<(&str, bool)> {
    broadcasts(sent)
        .into_iter()
        .map(|chat| (chat.content.as_str(), chat.unsigned_content.is_some()))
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
    server.at_tick_start(move |world| {
        world.add_observer(cancel);
    });
    server.queue(sender, &line("hello"));

    let sent = server.ticks_all(2);

    assert!(broadcasts(&sent).is_empty());
}

#[derive(Default)]
struct Quiet;

#[test]
fn a_chat_line_of_an_unlisted_player_names_no_profile() {
    let mut server = PlayServer::start(chat_app(), &[], 0);
    let (sender, _) = server.join(Uuid::from_u128(1), "Sender");
    server.on_player(sender, |world, player| {
        world.entity_mut(player).insert(Unlisted(Quiet));
    });
    server.queue(sender, &line("hello"));

    let sent = server.ticks_all(2);

    assert!(broadcasts(&sent).is_empty());
    let heard: Vec<Text<Named>> = sent
        .iter()
        .filter_map(|packet| match &packet.data {
            PacketPayload::DisguisedChat(chat) => {
                Some(chat.message.clone().map(&ItemHoverMap).unwrap())
            }
            _ => None,
        })
        .collect();
    assert_eq!(heard, [Text::plain("hello".to_owned())]);
}

#[test]
fn an_observer_that_replaces_a_chat_line_changes_its_broadcast() {
    #[derive(Resource)]
    struct Speaker(Option<Entity>);
    fn censor(mut event: On<ChatEvent>, mut commands: Commands) {
        commands.insert_resource(Speaker(event.player));
        event.content = "***".into();
    }
    let mut server = PlayServer::start(chat_app(), &[], 0);
    let (sender, _) = server.join(Uuid::from_u128(1), "Sender");
    server.at_tick_start(|world| {
        world.add_observer(censor);
    });
    server.queue(sender, &line("hello"));

    let (sent, speaker) = server.ticks_all_to(2, |world| world.resource::<Speaker>().0);

    let heard: Vec<(&str, Option<Text<Named>>)> = broadcasts(&sent)
        .into_iter()
        .map(|chat| {
            let shown = chat
                .unsigned_content
                .as_ref()
                .map(|content| content.clone().map(&ItemHoverMap).unwrap());
            (chat.content.as_str(), shown)
        })
        .collect();
    assert_eq!(heard, [("hello", Some(Text::plain("***".to_owned())))]);
    assert_eq!(speaker, Some(server.seen(sender).entity));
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

        let heard = heard(&sent);
        if broadcast {
            assert_eq!(heard, [(message, false)], "{case}");
        } else {
            assert!(heard.is_empty(), "{case}: {heard:?}");
        }

        let told: Vec<String> = sent
            .iter()
            .filter(|packet| matches!(packet.target, PacketTarget::SinglePlayer(target) if Some(target) == session))
            .filter_map(|packet| match &packet.data {
                PacketPayload::SystemChat { content, .. } => key(&content.clone().map(&ItemHoverMap).unwrap()).map(str::to_owned),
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
    let sender_name = serde_json::to_value(&chat.sender_name).unwrap();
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

#[derive(Clone, Deserialize)]
struct RecordedSession {
    case: String,
    services_keys: Vec<Bytes>,
    player: Uuid,
    expires_at: i64,
    public_key: Bytes,
    key_signature: Bytes,
    events: Vec<Value>,
}

#[derive(Clone, Deserialize)]
#[serde(try_from = "String")]
struct Bytes(Vec<u8>);

impl TryFrom<String> for Bytes {
    type Error = base64::DecodeError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        STANDARD.decode(text).map(Self)
    }
}

fn check_session_updates(
    case: &str,
    services: Option<ServicesKeys>,
    updates: &[&RecordedSession],
    reply: Option<&str>,
) {
    let mut app = chat_app();
    if let Some(services) = services {
        app.insert_resource(services);
    }
    let mut server = PlayServer::start(app, &[], 0);
    let (sender, _) = server.join(updates[0].player, "Sender");
    let (_, mut outgoing) = server.connect(sender);
    for (sent_before, update) in updates.iter().enumerate() {
        if sent_before > 0 {
            let others = ServicesKeys::from_der([&update.public_key.0]).unwrap();
            server.at_tick_start(move |world| world.insert_resource(others));
        }
        server.queue(
            sender,
            &ServerboundChatSessionUpdate(ChatSession {
                session_id: Uuid::from_u128(2),
                expires_at: update.expires_at,
                public_key: Bounded(&update.public_key.0),
                key_signature: Bounded(&update.key_signature.0),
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
        assert_eq!(heard(&sent), [("hello", false)], "{case}");
    }
}

#[test]
fn a_chat_session_update_gets_the_answer_of_the_vanilla_server() {
    let record: Vec<RecordedSession> = include_str!(
        "../../../../../../../tools/vanilla-server/experiments/chat-session-keys/record/sessions.jsonl"
    )
    .lines()
    .map(|row| serde_json::from_str(row).unwrap())
    .collect();
    let services = |row: &RecordedSession| {
        ServicesKeys::from_der(row.services_keys.iter().map(|key| &key.0)).unwrap()
    };
    for row in &record {
        let accepted = services(row).verify(
            row.player.into_bytes(),
            row.expires_at,
            &ProfilePublicKey::try_from(&row.public_key.0[..]).unwrap(),
            &row.key_signature.0,
        );
        assert_eq!(accepted, row.events.is_empty(), "{}", row.case);
    }

    let valid = record
        .iter()
        .find(|row| row.events.is_empty())
        .expect("the vanilla server accepts a session");
    let forged = record
        .iter()
        .find(|row| !row.events.is_empty())
        .expect("the vanilla server refuses a session");
    let earlier = RecordedSession {
        expires_at: valid.expires_at - 1,
        ..valid.clone()
    };
    let empty_key = RecordedSession {
        public_key: Bytes(Vec::new()),
        ..valid.clone()
    };
    let refusal = forged
        .events
        .iter()
        .find_map(|event| event["disconnect"]["translate"].as_str());
    assert!(refusal.is_some(), "{}", forged.case);
    for (case, services, updates, reply) in [
        (
            valid.case.as_str(),
            Some(services(valid)),
            &[valid][..],
            None,
        ),
        (&forged.case, Some(services(forged)), &[forged], refusal),
        (
            "a public key of 0 bytes",
            Some(services(valid)),
            &[&empty_key],
            Some("disconnect.genericReason"),
        ),
        (
            "an earlier expiry",
            Some(services(valid)),
            &[valid, &earlier],
            Some("multiplayer.disconnect.expired_public_key"),
        ),
        (
            "a repeat of the session",
            Some(services(valid)),
            &[valid, valid],
            None,
        ),
        ("no services keys", None, &[forged], None),
    ] {
        check_session_updates(case, services, updates, reply);
    }
}
