use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bytes::{Bytes, BytesMut};
use mcrs_minecraft_engine_bridge::{OutboundQueue, bridge_outbound, dispatch_encode};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind, ServerSideConnection};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::common::{BRAND_CHANNEL, ClientboundPayload, MAX_CLIENTBOUND_PAYLOAD};
use mcrs_minecraft_protocol::{CompressionThreshold, Decode, Packet, PacketDecoder};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundCustomPayload;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::mock_connection::{
    build_bridge_world, make_mock_raw_connection, register_player, run_system,
};

fn spawn_mock_player(
    world: &mut bevy_ecs::world::World,
    dim: Entity,
) -> (Entity, PlayerSession, OutboundReceiver) {
    let (raw, rx) = make_mock_raw_connection();
    let socket = world
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            OutboundQueue::default(),
            mcrs_minecraft_protocol::ConnectionState::Game,
        ))
        .id();
    let (_, session) = register_player(world, socket, dim);
    (socket, session, rx)
}

fn decode_custom_payloads(blob: &[u8]) -> Vec<(ResourceLocationBuf, Vec<u8>)> {
    let mut decoder = PacketDecoder::new();
    decoder.queue_bytes(BytesMut::from(blob));
    let mut payloads = Vec::new();
    while let Some(frame) = decoder
        .try_next_packet(CompressionThreshold::default())
        .unwrap()
    {
        assert_eq!(frame.id, ClientboundCustomPayload::ID);
        let mut body = &frame.body[..];
        let ClientboundCustomPayload(packet) = ClientboundCustomPayload::decode(&mut body).unwrap();
        assert!(body.is_empty());
        let ClientboundPayload::Raw(raw) = packet else {
            panic!("expected raw custom payload");
        };
        payloads.push((raw.channel.into(), raw.data.0.0.to_vec()));
    }
    payloads
}

#[test]
fn single_player_receives_exact_custom_payload_bytes() {
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(700).expect("nonzero");
    let (socket, session, mut rx) = spawn_mock_player(&mut world, dim);
    let channel = ResourceLocationBuf::read("example:alpha").unwrap();
    let data = Bytes::from_static(&[1, 2, 3, 255, 0, 42]);

    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write(OutboundPlayerPacket {
            target: PacketTarget::SinglePlayer(session),
            data: PacketPayload::CustomPayload {
                channel: channel.clone(),
                data: data.clone(),
            },
            session,
            epoch: 0,
        });

    run_system(&mut world, bridge_outbound);
    let queue = world.get::<OutboundQueue>(socket).unwrap();
    assert_eq!(queue.total_len(), 1);
    let queued = queue.iter().next().unwrap();
    assert!(!queued.changes_prediction());
    assert_eq!(queued.kind(), PacketKind::Other);

    run_system(&mut world, dispatch_encode);
    let blob = rx.try_recv().expect("one wire blob");
    assert_eq!(
        decode_custom_payloads(&blob),
        vec![(channel, data.to_vec())]
    );
    assert!(rx.try_recv().is_err());
}

#[test]
fn broadcast_shares_encoded_custom_payload_across_players() {
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(701).expect("nonzero");
    let (_, _, mut rx_a) = spawn_mock_player(&mut world, dim);
    let (_, _, mut rx_b) = spawn_mock_player(&mut world, dim);
    let channel = ResourceLocationBuf::read("example:broadcast").unwrap();
    let data = Bytes::from_static(b"hello-world");

    let before = world.resource::<BridgeTelemetry>().encode_calls_total;
    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write(OutboundPlayerPacket {
            target: PacketTarget::AllPlayers,
            data: PacketPayload::CustomPayload {
                channel: channel.clone(),
                data: data.clone(),
            },
            session: PlayerSession(0),
            epoch: 0,
        });

    run_system(&mut world, bridge_outbound);
    run_system(&mut world, dispatch_encode);

    let after = world.resource::<BridgeTelemetry>().encode_calls_total;
    assert_eq!(after - before, 1);

    let expected = vec![(channel, data.to_vec())];
    assert_eq!(decode_custom_payloads(&rx_a.try_recv().unwrap()), expected);
    assert_eq!(decode_custom_payloads(&rx_b.try_recv().unwrap()), expected);
    assert!(rx_a.try_recv().is_err());
    assert!(rx_b.try_recv().is_err());
}

#[test]
fn oversized_and_brand_custom_payloads_fail_without_corrupting_session() {
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(702).expect("nonzero");
    let (socket, session, mut rx) = spawn_mock_player(&mut world, dim);
    let channel = ResourceLocationBuf::read("example:oversized").unwrap();
    let oversized = Bytes::from(vec![7u8; MAX_CLIENTBOUND_PAYLOAD + 1]);
    let valid_channel = ResourceLocationBuf::read("example:after").unwrap();
    let valid_data = Bytes::from_static(&[9, 8, 7]);

    {
        let mut messages = world.resource_mut::<Messages<OutboundPlayerPacket>>();
        messages.write(OutboundPlayerPacket {
            target: PacketTarget::SinglePlayer(session),
            data: PacketPayload::CustomPayload {
                channel,
                data: oversized,
            },
            session,
            epoch: 0,
        });
        messages.write(OutboundPlayerPacket {
            target: PacketTarget::SinglePlayer(session),
            data: PacketPayload::CustomPayload {
                channel: BRAND_CHANNEL.into(),
                data: Bytes::from_static(b"bad"),
            },
            session,
            epoch: 0,
        });
        messages.write(OutboundPlayerPacket {
            target: PacketTarget::SinglePlayer(session),
            data: PacketPayload::CustomPayload {
                channel: valid_channel.clone(),
                data: valid_data.clone(),
            },
            session,
            epoch: 0,
        });
    }

    run_system(&mut world, bridge_outbound);
    run_system(&mut world, dispatch_encode);

    assert!(world.get::<ServerSideConnection>(socket).is_some());
    let blob = rx.try_recv().expect("valid payload must arrive");
    assert_eq!(
        decode_custom_payloads(&blob),
        vec![(valid_channel, valid_data.to_vec())]
    );
    assert!(rx.try_recv().is_err());
}
