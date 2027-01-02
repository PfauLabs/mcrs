use crate::host_app::{self, PlayServer};
use crate::mock_connection;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use bytes::BytesMut;
use mcrs_minecraft_engine_bridge::{OutboundQueue, bridge_outbound, dispatch_encode};
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketPayload, PacketTarget, UnsignedPlayerChat,
};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::login::LoginCompression;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    CompressionThreshold, ConnectionState, EndpointProfile, PROTOCOL_26_3, Packet, PacketDecoder,
};
use mcrs_minecraft_protocol_clientbound::chat::{ChatTypeId, FilterMask};
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundPlayerChat, PlayerChatBody};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{Bounded, Decode, Encode, VarInt};

fn chat() -> PacketPayload {
    chat_of("hi")
}

fn chat_of(content: &str) -> PacketPayload {
    PacketPayload::PlayerChat(Box::new(UnsignedPlayerChat {
        sender: Uuid::from_u128(1),
        content: content.to_owned(),
        timestamp: 0,
        unsigned_content: None,
        chat_type: ChatTypeId(0),
        sender_name: Text::text("A"),
        target_name: None,
    }))
}

fn body_of<'a>(chat: &'a UnsignedPlayerChat, scratch: &'a mut Vec<u8>) -> PlayerChatBody<'a> {
    PlayerChatBody {
        sender: chat.sender,
        index: VarInt(0),
        signature: None,
        content: Bounded(&chat.content),
        timestamp: chat.timestamp,
        salt: 0,
        last_seen: Bounded(Vec::new()),
        unsigned_content: None,
        filter: FilterMask::PassThrough,
        chat_type: chat.chat_type,
        sender_name: write_text(&chat.sender_name, &NoNames, scratch).unwrap(),
        target_name: None,
    }
}

fn login() -> PacketPayload {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    let (_, packets) = server.join(Uuid::from_u128(1), "A");
    packets
        .into_iter()
        .find(|packet| matches!(packet, PacketPayload::PlayerLogin(_)))
        .expect("a join sends login")
}

fn push(world: &mut World, session: PlayerSession, payload: PacketPayload) {
    world.write_message(OutboundPlayerPacket {
        target: PacketTarget::SinglePlayer(session),
        data: payload,
    });
    mock_connection::run_system(world, bridge_outbound);
}

fn playing(world: &mut World, socket: Entity) -> PlayerSession {
    let dim = world.spawn_empty().id();
    world.entity_mut(socket).insert(ConnectionState::Game);
    mock_connection::register_player(world, socket, dim).1
}

fn indexes(rx: &mut OutboundReceiver) -> Vec<i32> {
    mock_connection::received_frames(rx)
        .iter()
        .filter(|frame| frame.id == ClientboundPlayerChat::ID)
        .map(|frame| VarInt::decode(&mut &frame.body[..]).unwrap().0)
        .collect()
}

#[test]
fn chat_chain_index_counts_each_connection_from_zero_and_restarts_on_login() {
    let mut world = mock_connection::build_bridge_world();
    let (a, mut a_rx) = mock_connection::spawn_mock_connection(&mut world);
    let (b, mut b_rx) = mock_connection::spawn_mock_connection(&mut world);
    let a = playing(&mut world, a);
    let b = playing(&mut world, b);
    let run = |world: &mut World| mock_connection::run_system(world, dispatch_encode);

    push(&mut world, a, chat());
    push(&mut world, a, chat());
    run(&mut world);
    push(&mut world, a, chat());
    push(&mut world, b, chat());
    run(&mut world);
    assert_eq!(indexes(&mut a_rx), [0, 1, 2]);
    assert_eq!(
        indexes(&mut b_rx),
        [0],
        "each connection keeps its own index"
    );

    push(&mut world, a, login());
    push(&mut world, a, chat());
    run(&mut world);
    assert_eq!(indexes(&mut a_rx), [0], "login starts the index again");
}

#[test]
fn a_chat_line_to_several_connections_is_deflated_once_and_keeps_each_index() {
    let threshold = CompressionThreshold(256);
    let line = "a chat line of a player ".repeat(10);
    let mut world = mock_connection::build_bridge_world();
    let dim = world.spawn_empty().id();
    let mut clients = Vec::new();
    for earlier in [0, 3, 200] {
        let (mut raw, rx) = mock_connection::make_mock_raw_connection();
        raw = raw.with_profile(EndpointProfile::of(PROTOCOL_26_3).unwrap());
        raw.announce_compression(threshold);
        let entity = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                OutboundQueue::default(),
                ConnectionState::Game,
            ))
            .id();
        let (_, session) = mock_connection::register_player(&mut world, entity, dim);
        for _ in 0..earlier {
            push(&mut world, session, chat());
        }
        clients.push((entity, rx, earlier));
    }
    mock_connection::run_system(&mut world, dispatch_encode);
    let before = *world.resource::<BridgeTelemetry>();

    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write(OutboundPlayerPacket {
            target: PacketTarget::AllPlayers,
            data: chat_of(&line),
        });
    mock_connection::run_system(&mut world, bridge_outbound);
    mock_connection::run_system(&mut world, dispatch_encode);

    let after = *world.resource::<BridgeTelemetry>();
    assert_eq!(after.shared_frames_total - before.shared_frames_total, 1);
    assert_eq!(after.framed_appends_total - before.framed_appends_total, 3);
    let PacketPayload::PlayerChat(chat) = chat_of(&line) else {
        unreachable!("chat_of makes a PlayerChat");
    };
    for (_, rx, index) in &mut clients {
        let mut decoder = PacketDecoder::new();
        while let Ok(bytes) = rx.try_recv() {
            decoder.queue_bytes(BytesMut::from(&bytes[..]));
        }
        let announce = decoder
            .try_next_packet(CompressionThreshold::default())
            .unwrap()
            .unwrap();
        assert_eq!(announce.id, LoginCompression::ID);
        let last = std::iter::from_fn(|| decoder.try_next_packet(threshold).unwrap())
            .last()
            .unwrap();
        let mut expected = Vec::new();
        ClientboundPlayerChat {
            global_index: VarInt(*index),
            body: body_of(&chat, &mut Vec::new()),
        }
        .encode(&mut expected)
        .unwrap();
        assert_eq!(last.id, ClientboundPlayerChat::ID);
        assert_eq!(&last.body[..], &expected[..], "index {index}");
    }
}

fn frames_of(rx: &mut OutboundReceiver) -> (Vec<Vec<u8>>, BytesMut) {
    let mut wire = BytesMut::new();
    while let Ok(bytes) = rx.try_recv() {
        wire.extend_from_slice(&bytes);
    }
    let mut rest = &wire[..];
    let mut frames = Vec::new();
    while !rest.is_empty() {
        let len = VarInt::decode(&mut rest).unwrap().0 as usize;
        let (frame, tail) = rest.split_at_checked(len).unwrap();
        frames.push(frame.to_vec());
        rest = tail;
    }
    (frames, wire)
}

#[test]
fn the_threshold_decides_on_the_exact_length_of_the_packet_of_each_index() {
    let threshold = CompressionThreshold(256);
    let packet_len = |content: &str| {
        let PacketPayload::PlayerChat(chat) = chat_of(content) else {
            unreachable!("chat_of makes a PlayerChat");
        };
        let mut out = Vec::new();
        ClientboundPlayerChat {
            global_index: VarInt(0),
            body: body_of(&chat, &mut Vec::new()),
        }
        .encode(&mut out)
        .unwrap();
        VarInt(ClientboundPlayerChat::ID).written_size() + out.len()
    };
    let content = (0..400)
        .map(|len| "a".repeat(len))
        .find(|content| packet_len(content) == 255)
        .expect("a content makes a packet of 255 bytes");

    let mut world = mock_connection::build_bridge_world();
    let dim = world.spawn_empty().id();
    let mut clients = Vec::new();
    for earlier in [0, 0, 128, 128] {
        let (mut raw, rx) = mock_connection::make_mock_raw_connection();
        raw = raw.with_profile(EndpointProfile::of(PROTOCOL_26_3).unwrap());
        raw.announce_compression(threshold);
        let entity = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                OutboundQueue::default(),
                ConnectionState::Game,
            ))
            .id();
        let (_, session) = mock_connection::register_player(&mut world, entity, dim);
        for _ in 0..earlier {
            push(&mut world, session, chat());
        }
        clients.push((rx, earlier));
    }
    mock_connection::run_system(&mut world, dispatch_encode);
    for (rx, _) in &mut clients {
        frames_of(rx);
    }

    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write(OutboundPlayerPacket {
            target: PacketTarget::AllPlayers,
            data: chat_of(&content),
        });
    mock_connection::run_system(&mut world, bridge_outbound);
    mock_connection::run_system(&mut world, dispatch_encode);

    let PacketPayload::PlayerChat(chat) = chat_of(&content) else {
        unreachable!("chat_of makes a PlayerChat");
    };
    for (rx, index) in &mut clients {
        let (frames, wire) = frames_of(rx);
        let [frame] = &frames[..] else {
            panic!("one frame for index {index}");
        };
        let data_length = VarInt::decode(&mut &frame[..]).unwrap().0;
        let expected = if *index == 0 { 0 } else { 256 };
        assert_eq!(data_length, expected, "index {index}");

        let mut decoder = PacketDecoder::new();
        decoder.queue_bytes(wire);
        let packet = decoder.try_next_packet(threshold).unwrap().unwrap();
        let mut body = Vec::new();
        ClientboundPlayerChat {
            global_index: VarInt(*index),
            body: body_of(&chat, &mut Vec::new()),
        }
        .encode(&mut body)
        .unwrap();
        assert_eq!(packet.id, ClientboundPlayerChat::ID);
        assert_eq!(&packet.body[..], &body[..], "index {index}");
    }
}
