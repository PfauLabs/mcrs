use crate::mock_connection::{self, build_bridge_world, received_frames, spawn_mock_connection};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockEvent, ClientboundBlockUpdate,
};

use crate::support::{packed, sand_as_tag_and_as_members};
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{IntoSystem, System};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use bevy_tasks::{AsyncComputeTaskPool, ComputeTaskPool, TaskPool, TaskPoolBuilder};
use bytes::{BufMut, Bytes, BytesMut};
use mcrs_engine_tile_delta::{
    CrowdTable, EntityEvent, ReplicationCodec, RowBatch, RowTable, SubjectEvent, TileDelta,
    ViewerId,
};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_bridge::{
    DimInputs, EncodedPacket, OutboundQueue, PendingConnections, QueuedPacket, bridge_inbound,
    bridge_outbound, dispatch_encode, run_pending_flush,
};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_bus::{CrowdPicks, OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_connection::InboundPacketRate;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::{BridgeTelemetry, PacketKind, TickWake, Woken};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_attribute::AttributeSet;
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_network::{
    FrameBuffers, FrameJobs, FrameMaker, Framing, Inbound, Peer, RawConnection, Recipients,
    SharedAppend, SharedFrames, TransformLoan,
};
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::configuration::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::frame::{
    FrameTransform, PacketFrame, PacketLife, Subjects, TransformSelector,
};
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::login::LoginCompression;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, Encode, write_raw_record};
use mcrs_minecraft_protocol::{CompressionThreshold, Decode, PacketDecoder};
use mcrs_minecraft_protocol::{ConnectionState, Packet, PacketUnpacker};
use mcrs_minecraft_protocol::{EndpointProfile, PROTOCOL_26_3};
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::chunk::{ChunkData, LightData};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLevelChunkWithLight, ClientboundRespawn, ClientboundSystemChatPacket,
};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_protocol_translation::{Selector, Transform};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_replication::{
    AttributeState, PlayerData, PlayerEntries, PlayerProfile, PlayerSpawn, Pose,
};
use mcrs_minecraft_replication_codec::EntityCodec;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::Text;
use mcrs_voxel::ColumnPos;
use std::borrow::Cow;
use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;

fn chunk_load(chunk_bytes: &[u8]) -> PacketPayload {
    let column = ColumnPos::new(0, 0);
    let mut packet = Vec::new();
    ClientboundLevelChunkWithLight {
        pos: column,
        chunk_data: ChunkData {
            heightmaps: Vec::new(),
            data: chunk_bytes,
            block_entities: Cow::Borrowed(&[]),
        },
        light_data: LightData::default(),
    }
    .encode_with_id(&mut packet)
    .unwrap();
    PacketPayload::ChunkLoad {
        column,
        packet: packed(&packet),
    }
}

fn enqueue(world: &mut World, entity: Entity, count: usize) {
    let mut q = world
        .get_mut::<OutboundQueue>(entity)
        .expect("OutboundQueue present");
    for i in 0..count {
        q.push_queued(QueuedPacket::Payload(mock_connection::marker(i as u32)));
    }
}

fn run_dispatch(world: &mut World) {
    mock_connection::run_system(world, dispatch_encode);
}

#[test]
fn deep_queue_is_not_kicked() {
    let mut world = build_bridge_world();
    let (socket, _rx) = spawn_mock_connection(&mut world);

    let before_kick = world
        .resource::<BridgeTelemetry>()
        .disconnects
        .get(DisconnectCause::Overflow);

    for _ in 0..8 {
        enqueue(&mut world, socket, 512);
        run_dispatch(&mut world);
    }

    assert_eq!(
        world
            .resource::<BridgeTelemetry>()
            .disconnects
            .get(DisconnectCause::Overflow),
        before_kick,
        "a deep queue must not count as an overflow kick"
    );
    assert!(
        world.get::<ServerSideConnection>(socket).is_some(),
        "the connection must survive a deep queue"
    );
}

#[test]
fn adjacent_broadcasts_are_one_queue_entry_and_keep_their_order() {
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(700).expect("nonzero");
    let mut players = Vec::new();
    for _ in 0..3 {
        let (socket, rx) = spawn_mock_connection(&mut world);
        world.entity_mut(socket).insert(ConnectionState::Game);
        let (_, session) = mock_connection::register_player(&mut world, socket, dim);
        players.push((socket, session, rx));
    }
    let all = PacketTarget::AllPlayers;
    let writes = [
        (all.clone(), 0),
        (all.clone(), 1),
        (all.clone(), 2),
        (PacketTarget::SinglePlayer(players[1].1), 3),
        (all.clone(), 4),
        (all.clone(), 5),
        (PacketTarget::AllInDim(dim), 6),
        (all.clone(), 7),
    ];
    for (target, seq) in writes {
        mock_connection::write_packet(&mut world, target, seq);
    }

    mock_connection::run_system(&mut world, bridge_outbound);

    let entries: Vec<Vec<u32>> = players
        .iter()
        .map(|&(socket, _, _)| {
            let queue = world.get::<OutboundQueue>(socket).unwrap();
            queue
                .iter()
                .map(|queued| match queued {
                    QueuedPacket::Run(run) => run.count,
                    _ => 1,
                })
                .collect()
        })
        .collect();
    assert_eq!(
        entries,
        [vec![3, 2, 1, 1], vec![3, 1, 2, 1, 1], vec![3, 2, 1, 1]]
    );

    run_dispatch(&mut world);

    let received: Vec<Vec<i32>> = players
        .iter_mut()
        .map(|(_, _, rx)| {
            received_frames(rx)
                .iter()
                .map(|frame| {
                    let packet = ClientboundBlockEvent::decode(&mut &frame.body[..]).unwrap();
                    packet.block.0
                })
                .collect()
        })
        .collect();
    let broadcast = vec![0, 1, 2, 4, 5, 6, 7];
    assert_eq!(received, [broadcast.clone(), (0..8).collect(), broadcast]);
    let telemetry = world.resource::<BridgeTelemetry>();
    assert_eq!(
        [
            telemetry.outbound_messages_consumed_total,
            telemetry.encode_calls_total,
            telemetry.packets.get(PacketKind::Other),
            telemetry.shared_appends_total,
        ],
        [8, 8, 22, 21]
    );
}

#[test]
fn coalesce_single_write_per_tick() {
    use mcrs_minecraft_wire::BlockStateNumber;
    use mcrs_voxel::BlockPos;

    let mut world = build_bridge_world();
    let (socket, mut rx) = spawn_mock_connection(&mut world);

    {
        let mut q = world
            .get_mut::<OutboundQueue>(socket)
            .expect("OutboundQueue");
        for i in 0..5u32 {
            q.push_queued(QueuedPacket::Payload(PacketPayload::BlockUpdate(
                ClientboundBlockUpdate {
                    block_pos: BlockPos::new(i as i32, 64, 0),
                    block_state_id: BlockStateNumber(i as u16),
                },
            )));
        }
    }

    run_dispatch(&mut world);

    let blob1 = rx.try_recv().expect("one blob should be sent");
    assert!(!blob1.is_empty(), "blob must not be empty");
    assert!(
        rx.try_recv().is_err(),
        "exactly one blob per tick, not more"
    );
}

#[test]
fn section_blocks_update_encodes() {
    use mcrs_minecraft_protocol::Encode;
    use mcrs_minecraft_protocol_clientbound::chunk::ChunkBlockUpdateEntry;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSectionBlocksUpdate;
    use mcrs_voxel::SectionPos;

    let packet = ClientboundSectionBlocksUpdate {
        chunk_pos: SectionPos::new(12, -4, 12),
        blocks: vec![
            ChunkBlockUpdateEntry::new().with_off_x(10).with_off_y(6),
            ChunkBlockUpdateEntry::new().with_off_x(10).with_off_y(7),
        ]
        .into(),
    };
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();

    let mut world = build_bridge_world();
    let (socket, mut rx) = spawn_mock_connection(&mut world);
    world
        .get_mut::<OutboundQueue>(socket)
        .expect("OutboundQueue")
        .push_queued(QueuedPacket::Payload(PacketPayload::SectionBlocksUpdate(
            packet,
        )));

    run_dispatch(&mut world);

    let mut decoder = PacketDecoder::new();
    decoder.queue_bytes(BytesMut::from(&rx.try_recv().expect("one blob")[..]));
    let frame = decoder
        .try_next_packet(CompressionThreshold::default())
        .unwrap()
        .expect("one frame");
    assert_eq!(frame.id, ClientboundSectionBlocksUpdate::ID);
    assert_eq!(&frame.body[..], &body[..]);
    assert!(
        decoder
            .try_next_packet(CompressionThreshold::default())
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_shared_column_is_framed_once_for_each_threshold() {
    let mut world = build_bridge_world();
    let thresholds = [None, None, Some(256), Some(256)];
    let mut sockets = Vec::new();
    for threshold in thresholds {
        let (mut raw, rx) = mock_connection::make_mock_raw_connection();
        raw = raw.with_profile(EndpointProfile::of(PROTOCOL_26_3).unwrap());
        if let Some(threshold) = threshold {
            raw.announce_compression(CompressionThreshold(threshold));
        }
        let entity = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                OutboundQueue::default(),
            ))
            .id();
        sockets.push((entity, rx, threshold));
    }
    let column = chunk_load(&[0x80u8; 2000]);
    let PacketPayload::ChunkLoad { packet, .. } = &column else {
        unreachable!("chunk_load makes a ChunkLoad");
    };
    let mut unpacker = PacketUnpacker::default();
    let mut expected = packet.unpack(&mut unpacker).expect("the packet unpacks");
    let expected_id = VarInt::decode(&mut expected).unwrap().0;
    let expected_body = expected.to_vec();
    let dim = world.spawn_empty().id();
    for (socket, _, _) in &sockets {
        world.entity_mut(*socket).insert(ConnectionState::Game);
        mock_connection::register_player(&mut world, *socket, dim);
    }
    world.write_message(OutboundPlayerPacket {
        target: PacketTarget::AllPlayers,
        data: column.clone(),
    });
    mock_connection::run_system(&mut world, bridge_outbound);

    run_dispatch(&mut world);

    let telemetry = *world.resource::<BridgeTelemetry>();
    assert_eq!(
        telemetry.shared_frames_total, 1,
        "the packed frame serves the compressed connections, so only the plain ones need a frame"
    );
    assert_eq!(telemetry.framed_appends_total, 4);
    for (_, rx, threshold) in &mut sockets {
        let mut decoder = PacketDecoder::new();
        decoder.queue_bytes(BytesMut::from(&rx.try_recv().unwrap()[..]));
        let mut compression = CompressionThreshold::default();
        if let Some(threshold) = threshold {
            let announce = decoder.try_next_packet(compression).unwrap().unwrap();
            assert_eq!(announce.id, LoginCompression::ID);
            compression = CompressionThreshold(*threshold);
        }
        let frame = decoder.try_next_packet(compression).unwrap().unwrap();
        assert_eq!(frame.id, expected_id, "threshold {threshold:?}");
        assert_eq!(
            &frame.body[..],
            &expected_body[..],
            "threshold {threshold:?}"
        );
        assert!(decoder.try_next_packet(compression).unwrap().is_none());
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Wire {
    Update(i32),
    Event(i32),
    Own(i32),
    Position,
}

fn payload_of(wire: &Wire) -> PacketPayload {
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundBlockEvent, ClientboundPlayerPosition, ClientboundUpdateAttributes,
    };
    use mcrs_minecraft_wire::BlockStateNumber;
    use mcrs_voxel::BlockPos;

    match *wire {
        Wire::Update(x) => PacketPayload::BlockUpdate(ClientboundBlockUpdate {
            block_pos: BlockPos::new(x, 64, 0),
            block_state_id: BlockStateNumber(1),
        }),
        Wire::Event(x) => PacketPayload::BlockEvent(ClientboundBlockEvent {
            pos: BlockPos::new(x, 64, 0),
            action: 0,
            param: 0,
            block: VarInt(1),
        }),
        Wire::Own(entity_id) => {
            let mut packet = Vec::new();
            ClientboundUpdateAttributes {
                entity_id: VarInt(entity_id),
                attributes: Vec::new(),
            }
            .encode_with_id(&mut packet)
            .unwrap();
            PacketPayload::OwnEntityState(packet.into())
        }
        Wire::Position => PacketPayload::PlayerPosition(ClientboundPlayerPosition {
            teleport_id: VarInt(1),
            position: bevy_math::DVec3::ZERO,
            velocity: bevy_math::DVec3::ZERO,
            look: mcrs_minecraft_core::Look::default(),
            flags: mcrs_minecraft_core::RelativeFlags::default(),
        }),
    }
}

fn wire_of(frames: &[PacketFrame]) -> Vec<Wire> {
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundBlockEvent, ClientboundPlayerPosition, ClientboundUpdateAttributes,
    };

    let mut wire = Vec::new();
    for frame in frames {
        let mut body = &frame.body[..];
        wire.push(match frame.id {
            ClientboundBlockUpdate::ID => Wire::Update(
                ClientboundBlockUpdate::decode(&mut body)
                    .unwrap()
                    .block_pos
                    .x,
            ),
            ClientboundBlockEvent::ID => {
                Wire::Event(ClientboundBlockEvent::decode(&mut body).unwrap().pos.x)
            }
            ClientboundUpdateAttributes::ID => Wire::Own(
                ClientboundUpdateAttributes::decode(&mut body)
                    .unwrap()
                    .entity_id
                    .0,
            ),
            ClientboundPlayerPosition::ID => Wire::Position,
            id => panic!("an unexpected packet {id}"),
        });
    }
    wire
}

fn queued(payload: PacketPayload) -> QueuedPacket {
    match payload {
        PacketPayload::OwnEntityState(packet) => QueuedPacket::Encoded(EncodedPacket {
            kind: PacketKind::Other,
            life: PacketLife::Dispatch,
            packet,
        }),
        payload => QueuedPacket::Payload(payload),
    }
}

#[test]
fn the_packets_of_a_tick_go_out_in_the_order_written() {
    let mut world = build_bridge_world();
    let (socket, mut rx) = spawn_mock_connection(&mut world);
    let written: Vec<Wire> = (0..300)
        .map(|x| match x {
            0 => Wire::Own(x),
            150 => Wire::Position,
            x if x % 10 == 5 => Wire::Update(x),
            x => Wire::Event(x),
        })
        .collect();
    let mut queue = world.get_mut::<OutboundQueue>(socket).unwrap();
    for wire in &written {
        queue.push_queued(queued(payload_of(wire)));
    }

    run_dispatch(&mut world);
    assert_eq!(wire_of(&mock_connection::received_frames(&mut rx)), written);

    run_dispatch(&mut world);
    assert!(rx.try_recv().is_err(), "an empty tick sends nothing");
}

const BLOCK_POTENT_SULFUR: i32 = 1100;

fn system_chat(nbt: &[Vec<u8>]) -> Vec<u8> {
    let mut packet = Vec::new();
    VarInt(play_clientbound::SYSTEM_CHAT)
        .encode(&mut packet)
        .unwrap();
    packet.extend(nbt.concat());
    packet.push(0);
    packet
}

fn string_field(name: &str, value: &str) -> Vec<u8> {
    let text = |text: &str| [&(text.len() as u16).to_be_bytes(), text.as_bytes()].concat();
    [vec![8], text(name), text(value)].concat()
}

fn plain_chat(line: &str) -> Vec<u8> {
    system_chat(&[vec![10], string_field("text", line), vec![0]])
}

fn hover_chat(name: &str) -> Vec<u8> {
    system_chat(&[
        vec![10],
        string_field("text", name),
        vec![10, 0, 11],
        b"hover_event".to_vec(),
        string_field("action", "show_entity"),
        string_field("id", "minecraft:player"),
        string_field("name", name),
        string_field("uuid", "00000000-0000-0000-0000-000000000001"),
        vec![0, 0],
    ])
}

fn block_event(block: i32) -> Vec<u8> {
    let mut packet = Vec::new();
    ClientboundBlockEvent {
        pos: mcrs_voxel::BlockPos::new(1, 64, 2),
        action: 1,
        param: 2,
        block: VarInt(block),
    }
    .encode_with_id(&mut packet)
    .unwrap();
    packet
}

#[derive(Clone)]
struct Lines(mpsc::Sender<Vec<u8>>);

impl io::Write for Lines {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        self.0.send(line.to_vec()).map_err(io::Error::other)?;
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn log_of(work: impl FnOnce()) -> String {
    let (sender, lines) = mpsc::channel();
    let lines_of = Lines(sender);
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_writer(move || lines_of.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, work);
    String::from_utf8(lines.try_iter().flatten().collect()).unwrap()
}

#[derive(PartialEq, Debug)]
struct Received {
    wire: Vec<u8>,
    tally: String,
}

const RUN_PROTOCOLS: [Option<i32>; 7] = [
    Some(769),
    Some(769),
    Some(774),
    Some(774),
    Some(775),
    Some(775),
    None,
];

async fn playing_client(
    profile: &'static EndpointProfile,
) -> (RawConnection<Transform>, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (stream, remote) = listener.accept().await.unwrap();
    let mut connection = PacketIo::new(stream).into_raw_connection(
        Peer::Known(remote),
        profile,
        Inbound::FromClient,
        Selector::default().select(profile).unwrap(),
        None,
        Framing::default(),
    );
    connection.announce_compression(CompressionThreshold(64));
    connection.finish_login(
        GameProfile {
            id: Uuid::nil(),
            username: Bounded("Steve"),
            properties: Cow::default(),
        },
        Uuid::nil(),
    );
    connection.login_acknowledged();
    connection
        .append(
            &ClientboundFinishConfiguration,
            &mut FrameBuffers::default(),
        )
        .unwrap();
    (connection, peer)
}

fn made_frames(
    recipients: &mut Recipients<Transform>,
    connections: &mut [(RawConnection<Transform>, TcpStream)],
) -> SharedFrames<Transform> {
    let mut frames = SharedFrames::default();
    frames.count(recipients);
    let mut jobs = FrameJobs::default();
    jobs.plan(&mut frames);
    let mut maker = FrameMaker::default();
    for job in jobs.at_once() {
        let lender = usize::try_from(job.lender()).unwrap();
        connections[lender].0.make_frame(job, &mut maker);
    }
    jobs.settle(&mut frames);
    for mut planned in jobs.tasks(1) {
        for (lender, transform) in planned.task.transforms() {
            let lender = usize::try_from(lender).unwrap();
            *transform = Some(connections[lender].0.clone_transform());
        }
        planned.task.run().settle(&mut frames);
    }
    frames
}

async fn received(packets: &[Vec<u8>], as_run: bool) -> (Vec<Received>, Vec<SharedAppend>) {
    let mut buffers = FrameBuffers::default();
    let mut connections = Vec::new();
    for protocol in RUN_PROTOCOLS {
        let profile = protocol.map_or(EndpointProfile::NATIVE, |protocol| {
            EndpointProfile::of(protocol).unwrap()
        });
        connections.push(playing_client(profile).await);
    }

    let packets: Vec<Bytes> = packets.iter().cloned().map(Bytes::from).collect();
    let mut run = BytesMut::new();
    for packet in &packets {
        write_raw_record(&mut run, packet).unwrap();
    }
    let run = run.freeze();
    let mut recipients = Recipients::<Transform>::default();
    for (lender, (connection, _)) in (0..).zip(&connections) {
        recipients.visit(lender);
        if as_run {
            connection.add_run_recipient(
                &run,
                Subjects::Any,
                PacketLife::Dispatch,
                &mut recipients,
            );
        } else {
            for packet in &packets {
                connection.add_shared_recipient(packet, PacketLife::Dispatch, &mut recipients);
            }
        }
    }
    let frames = made_frames(&mut recipients, &mut connections);
    let mut appends = Vec::new();
    for (connection, _) in &mut connections {
        if as_run {
            let append = connection.append_run(&run, Subjects::Any, &frames, &mut buffers);
            appends.push(append.unwrap());
        } else {
            for packet in &packets {
                connection
                    .append_shared(packet, &frames, &mut buffers)
                    .unwrap();
            }
        }
        connection.flush().unwrap();
    }

    let mut received = Vec::new();
    for (connection, mut peer) in connections {
        let tally = log_of(|| drop(connection));
        let mut wire = Vec::new();
        peer.read_to_end(&mut wire).await.unwrap();
        received.push(Received { wire, tally });
    }
    (received, appends)
}

fn last_body(wire: &[u8]) -> Vec<u8> {
    bodies(wire).pop().unwrap_or_default()
}

fn bodies(wire: &[u8]) -> Vec<Vec<u8>> {
    let mut decoder = PacketDecoder::new();
    decoder.queue_bytes(BytesMut::from(wire));
    let mut compression = CompressionThreshold::default();
    let mut bodies = Vec::new();
    while let Some(frame) = decoder.try_next_packet(compression).unwrap() {
        if frame.id == LoginCompression::ID && compression == CompressionThreshold::default() {
            compression = CompressionThreshold(64);
        }
        bodies.push(frame.body.to_vec());
    }
    bodies
}

fn holds(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

#[test]
fn a_run_reaches_older_clients_as_its_packets_one_at_a_time() {
    use SharedAppend::{Framed, Unframed};

    struct Case {
        name: &'static str,
        packets: Vec<Vec<u8>>,
        appends: [SharedAppend; 7],
        dropped: u64,
        hover_key_of_769: Option<&'static str>,
    }
    let shared = [Framed, Framed, Framed, Framed, Framed, Framed, Unframed];
    let alone = [Unframed; 7];
    let cases = [
        Case {
            name: "chat that no hop rewrites",
            packets: vec![plain_chat("first"), plain_chat(&"long ".repeat(40))],
            appends: shared,
            dropped: 0,
            hover_key_of_769: None,
        },
        Case {
            name: "chat with a hover",
            packets: vec![hover_chat("Bob"), plain_chat("then"), hover_chat("Alice")],
            appends: shared,
            dropped: 0,
            hover_key_of_769: Some("hoverEvent"),
        },
        Case {
            name: "block events of which the older hops drop some",
            packets: vec![
                block_event(1),
                block_event(BLOCK_POTENT_SULFUR),
                block_event(2),
            ],
            appends: alone,
            dropped: 1,
            hover_key_of_769: None,
        },
        Case {
            name: "block events that the older hops drop whole",
            packets: vec![block_event(BLOCK_POTENT_SULFUR); 2],
            appends: alone,
            dropped: 2,
            hover_key_of_769: None,
        },
    ];
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for case in cases {
        let (one_at_a_time, _) = runtime.block_on(received(&case.packets, false));
        let (as_run, appends) = runtime.block_on(received(&case.packets, true));

        assert_eq!(as_run, one_at_a_time, "{}", case.name);
        assert_eq!(appends, case.appends, "{}", case.name);
        for (received, protocol) in as_run.iter().zip(RUN_PROTOCOLS) {
            let dropped = format!("dropped={} ", case.dropped);
            assert_eq!(
                received.tally.contains(&dropped),
                protocol.is_some(),
                "{} {protocol:?}: {}",
                case.name,
                received.tally
            );
        }
        if let Some(key) = case.hover_key_of_769 {
            let body = last_body(&as_run[0].wire);
            assert!(holds(&body, key.as_bytes()), "{}", case.name);
        }
    }
}

fn spawn_playing_client(
    world: &mut World,
    runtime: &tokio::runtime::Runtime,
    protocol: i32,
) -> (Entity, TcpStream) {
    let profile = EndpointProfile::of(protocol).unwrap();
    let (raw, peer) = runtime.block_on(playing_client(profile));
    let connection = world
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            OutboundQueue::default(),
        ))
        .id();
    (connection, peer)
}

fn kick() -> OutboundPlayerPacket {
    OutboundPlayerPacket {
        target: PacketTarget::AllPlayers,
        data: PacketPayload::Disconnect {
            cause: DisconnectCause::Kicked,
            reason: Text::text("Goodbye."),
        },
    }
}

fn queued_kick() -> QueuedPacket {
    let mut scratch = Vec::new();
    let reason =
        write_text(&<Text>::text("Goodbye."), &NoNames, &mut scratch).expect("the reason encodes");
    QueuedPacket::Disconnect {
        cause: DisconnectCause::Kicked,
        reason: Some(Bytes::copy_from_slice(reason.as_bytes())),
    }
}

fn ends(world: &World) -> Vec<(DisconnectCause, u64)> {
    world
        .resource::<BridgeTelemetry>()
        .disconnects
        .iter()
        .filter(|&(_, count)| count > 0)
        .collect()
}

const SESSION_ENDED: &str = "translated session ended";

#[test]
fn a_kick_leaves_the_translation_session_to_the_task_that_writes_the_reason() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let (connection, mut peer) = spawn_playing_client(&mut world, &runtime, 769);
    enqueue(&mut world, connection, 3);
    let mut queue = world.get_mut::<OutboundQueue>(connection).unwrap();
    queue.push_queued(queued_kick());

    let on_the_tick = log_of(|| {
        run_dispatch(&mut world);
        world.flush();
    });
    let mut wire = Vec::new();
    let on_the_writer = log_of(|| {
        runtime.block_on(peer.read_to_end(&mut wire)).unwrap();
    });

    assert!(world.get_entity(connection).is_err());
    assert_eq!(ends(&world), [(DisconnectCause::Kicked, 1)]);
    assert!(!on_the_tick.contains(SESSION_ENDED), "{on_the_tick}");
    assert!(on_the_writer.contains(SESSION_ENDED), "{on_the_writer}");
    assert!(holds(&last_body(&wire), b"Goodbye."));
}

#[test]
fn a_kick_reaches_a_client_without_the_tag_as_the_members() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    world.insert_resource(SetForm::Members);
    world.insert_resource(CurrentRegistries::new(test_registries().clone()));
    world.insert_resource(test_item_table());
    let (tagged, members) = sand_as_tag_and_as_members();
    let (connection, mut peer) = spawn_playing_client(&mut world, &runtime, PROTOCOL_26_3);
    world.entity_mut(connection).insert(ConnectionState::Game);
    let dim = Entity::from_raw_u32(700).unwrap();
    let (_, session) = mock_connection::register_player(&mut world, connection, dim);
    world.write_message(OutboundPlayerPacket {
        target: PacketTarget::SinglePlayer(session),
        data: PacketPayload::Disconnect {
            cause: DisconnectCause::Kicked,
            reason: tagged,
        },
    });

    mock_connection::run_system(&mut world, bridge_outbound);
    run_dispatch(&mut world);
    world.flush();
    let mut wire = Vec::new();
    runtime.block_on(peer.read_to_end(&mut wire)).unwrap();

    let mut scratch = Vec::new();
    let expected = write_text(&members, &NoNames, &mut scratch).expect("the text encodes");
    assert!(holds(&last_body(&wire), expected.as_bytes()));
}

#[test]
fn a_text_that_does_not_encode_leaves_its_packet_with_an_empty_text() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let (connection, mut peer) = spawn_playing_client(&mut world, &runtime, PROTOCOL_26_3);
    world.entity_mut(connection).insert(ConnectionState::Game);
    let dim = Entity::from_raw_u32(700).unwrap();
    let (_, session) = mock_connection::register_player(&mut world, connection, dim);
    world.write_message(OutboundPlayerPacket {
        target: PacketTarget::SinglePlayer(session),
        data: PacketPayload::PlayerCombatKill {
            player_id: VarInt(7),
            message: Text::text("a".repeat(70_000)),
        },
    });

    mock_connection::run_system(&mut world, bridge_outbound);
    run_dispatch(&mut world);
    world.entity_mut(connection).despawn();
    let mut wire = Vec::new();
    runtime.block_on(peer.read_to_end(&mut wire)).unwrap();

    let mut scratch = Vec::new();
    let mut expected = Vec::new();
    VarInt(7).encode(&mut expected).unwrap();
    write_text(&<Text>::default(), &NoNames, &mut scratch)
        .expect("the empty text encodes")
        .encode(&mut expected)
        .unwrap();
    assert_eq!(last_body(&wire), expected);
}

#[test]
fn a_peer_that_left_costs_no_encoding_and_keeps_the_cause_of_its_kick() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    for kicked in [false, true] {
        let (connection, peer) = spawn_playing_client(&mut world, &runtime, 769);
        drop(peer);
        runtime.block_on(async {
            let mut connection = world.get_mut::<ServerSideConnection>(connection).unwrap();
            while !connection.raw.peer_left() {
                tokio::task::yield_now().await;
            }
        });
        enqueue(&mut world, connection, 3);
        if kicked {
            let mut queue = world.get_mut::<OutboundQueue>(connection).unwrap();
            queue.push_queued(queued_kick());
        }

        run_dispatch(&mut world);
        world.flush();

        let telemetry = world.resource::<BridgeTelemetry>();
        assert_eq!(telemetry.encode_calls_total, 0);
        assert_eq!(telemetry.shared_appends_total, 0);
        assert_eq!(world.get_entity(connection).is_err(), kicked);
    }
    assert_eq!(ends(&world), [(DisconnectCause::Kicked, 1)]);
}

#[test]
fn an_idle_connection_is_visited_once_a_second_and_ended_when_its_peer_closes() {
    const TICKS: usize = 20;

    let mut world = build_bridge_world();
    world.init_resource::<DimInputs>();
    world.insert_resource(PacketDispatcher::serverbound());
    let mut spawn_in_play = || {
        let (raw, outgoing, inbound) = mock_connection::make_mock_raw_connection_full();
        let connection = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                ConnectionState::Game,
                InboundPacketRate::default(),
                OutboundQueue::default(),
            ))
            .id();
        (connection, outgoing, inbound)
    };
    let (closing, _outgoing, inbound) = spawn_in_play();
    let (stalled, outgoing, _inbound) = spawn_in_play();
    let (written, mut frames, _inbound) = spawn_in_play();
    let dim = Entity::from_raw_u32(700).unwrap();
    let (_, session) = mock_connection::register_player(&mut world, written, dim);
    let tick = |world: &mut World| {
        world.run_system_cached(bridge_outbound).unwrap();
        world.run_system_cached(dispatch_encode).unwrap();
    };
    tick(&mut world);

    let visited = |world: &World| {
        let connection = world.entity(closing);
        let ticks = connection.get_change_ticks::<ServerSideConnection>();
        ticks.unwrap().changed.get()
    };
    let mut visits = vec![visited(&world)];
    for seq in 0..TICKS {
        mock_connection::write_packet(&mut world, PacketTarget::SinglePlayer(session), seq as u32);
        tick(&mut world);
        assert_eq!(received_frames(&mut frames).len(), 1, "{seq}");
        visits.push(visited(&world));
    }
    visits.dedup();
    assert_eq!(visits.len(), 2);

    drop(outgoing);
    for _ in 0..TICKS {
        tick(&mut world);
    }
    assert!(world.get_entity(stalled).is_err());

    drop(inbound);
    world.run_system_cached(bridge_inbound).unwrap();
    assert!(world.get_entity(closing).is_err());
    assert!(world.get_entity(written).is_ok());
}

#[test]
fn a_flush_leaves_no_connection_for_the_next_ticks_to_visit() {
    const TICKS: usize = 20;
    const CONNECTIONS: usize = 30;

    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(700).unwrap();
    let mut clients: Vec<_> = (0..CONNECTIONS)
        .map(|_| {
            let (connection, frames) = spawn_mock_connection(&mut world);
            world.entity_mut(connection).insert(ConnectionState::Game);
            mock_connection::register_player(&mut world, connection, dim);
            (connection, frames)
        })
        .collect();
    let visits = |world: &World| -> Vec<u32> {
        let ticks = clients.iter().map(|&(connection, _)| {
            let connection = world.entity(connection);
            let ticks = connection.get_change_ticks::<ServerSideConnection>();
            ticks.unwrap().changed.get()
        });
        ticks.collect()
    };
    world.run_system_cached(dispatch_encode).unwrap();
    mock_connection::write_packet(&mut world, PacketTarget::AllPlayers, 7);
    run_pending_flush(&mut world);

    let mut last = visits(&world);
    let mut visited = [0; CONNECTIONS];
    for _ in 0..TICKS {
        world.run_system_cached(dispatch_encode).unwrap();
        let now = visits(&world);
        for ((count, now), last) in visited.iter_mut().zip(&now).zip(&last) {
            *count += usize::from(now != last);
        }
        last = now;
    }
    assert_eq!(visited, [1; CONNECTIONS]);
    for (_, frames) in &mut clients {
        assert_eq!(received_frames(frames).len(), 1);
    }
}

fn chat_of(packet: &[u8]) -> PacketPayload {
    let mut body = packet;
    VarInt::decode(&mut body).unwrap();
    let chat = ClientboundSystemChatPacket::decode(&mut body).unwrap();
    PacketPayload::SystemChat {
        content: chat.content.to_text().unwrap(),
        overlay: chat.overlay,
    }
}

fn sprite_chat() -> Vec<u8> {
    system_chat(&[
        vec![10],
        string_field("sprite", "minecraft:block/stone"),
        vec![0],
    ])
}

#[derive(PartialEq, Debug)]
struct Dispatched {
    wires: Vec<Vec<u8>>,
    sessions: Vec<String>,
    telemetry: BridgeTelemetry,
}

const CHAT_RUNS: u64 = 4;

const CHAT_ROUNDS: u64 = 6;

const CHATS_IN_A_RUN: u64 = CHAT_ROUNDS * 3;

const GAINS: u16 = 64;

fn gained_by_each(viewers: usize) -> Vec<Vec<Bytes>> {
    let mut bundles = vec![Vec::new(); viewers];
    for gain in 0..GAINS {
        let mut codec = codec_after(vec![vec![PlayerData::Spawn(spawn_at(f64::from(gain)))]]);
        let bundle = gained(&mut codec);
        for chunks in &mut bundles {
            chunks.push(bundle.clone());
        }
    }
    bundles
}

fn dispatched_broadcasts() -> Dispatched {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(700).unwrap();
    let mut sessions = Vec::new();
    let mut clients = Vec::new();
    let native = EndpointProfile::NATIVE.protocol();
    for protocol in [
        769,
        769,
        774,
        774,
        775,
        775,
        PROTOCOL_26_3,
        PROTOCOL_26_3,
        native,
        native,
    ] {
        clients.push(spawn_playing_client(&mut world, &runtime, protocol));
    }
    clients.insert(3, spawn_playing_client(&mut world, &runtime, 774));
    let (left, left_peer) = spawn_playing_client(&mut world, &runtime, 769);
    leave(&mut world, &runtime, left, left_peer);
    let connections: Vec<Entity> = [left]
        .into_iter()
        .chain(clients.iter().map(|&(connection, _)| connection))
        .collect();
    for &connection in &connections {
        world.entity_mut(connection).insert(ConnectionState::Game);
        sessions.push(mock_connection::register_player(&mut world, connection, dim).1);
    }

    for run in 0..CHAT_RUNS {
        for line in 0..CHAT_ROUNDS {
            let line = format!("{run} {line} {}", "long ".repeat(500));
            for chat in [plain_chat(&line), hover_chat(&line), sprite_chat()] {
                world.write_message(OutboundPlayerPacket {
                    target: PacketTarget::AllPlayers,
                    data: chat_of(&chat),
                });
            }
        }
        mock_connection::write_packet(
            &mut world,
            PacketTarget::AllPlayers,
            BLOCK_POTENT_SULFUR as u32,
        );
        if run == 0 {
            let gained = gained_by_each(sessions.len());
            for (&session, chunks) in sessions.iter().zip(gained) {
                world.write_message(OutboundPlayerPacket {
                    target: PacketTarget::SinglePlayer(session),
                    data: PacketPayload::Replication(chunks),
                });
            }
        }
        if run == 1 {
            world.write_message(OutboundPlayerPacket {
                target: PacketTarget::SinglePlayer(sessions[4]),
                ..kick()
            });
        }
    }
    mock_connection::run_system(&mut world, bridge_outbound);

    dispatched(world, &runtime, &connections, clients)
}

fn leave(world: &mut World, runtime: &Runtime, connection: Entity, peer: TcpStream) {
    drop(peer);
    runtime.block_on(async {
        let mut left = world.get_mut::<ServerSideConnection>(connection).unwrap();
        while !left.raw.peer_left() {
            tokio::task::yield_now().await;
        }
    });
}

fn dispatched(
    mut world: World,
    runtime: &Runtime,
    connections: &[Entity],
    mut clients: Vec<(Entity, TcpStream)>,
) -> Dispatched {
    let mut wires = Vec::new();
    let log = log_of(|| {
        run_dispatch(&mut world);
        world.flush();
        for &connection in connections {
            world.despawn(connection);
        }
        for (_, peer) in &mut clients {
            let mut wire = Vec::new();
            runtime.block_on(peer.read_to_end(&mut wire)).unwrap();
            wires.push(wire);
        }
    });
    let mut sessions: Vec<String> = log
        .lines()
        .filter(|line| line.contains(SESSION_ENDED))
        .map(str::to_owned)
        .collect();
    sessions.sort();
    Dispatched {
        wires,
        sessions,
        telemetry: *world.resource::<BridgeTelemetry>(),
    }
}

const CROWD: [i32; 12] = [
    769,
    769,
    769,
    774,
    774,
    774,
    775,
    775,
    775,
    PROTOCOL_26_3,
    PROTOCOL_26_3,
    PROTOCOL_26_3,
];

fn crowd_rows() -> RowTable {
    let subjects: Vec<EntityId> = (2..8).map(EntityId).collect();
    let mut codec = EntityCodec::default();
    let mut table = CrowdTable::default();
    for tick in 0..16u64 {
        let events = subjects.iter().flat_map(|&subject| {
            let at = pose(f64::from(tick as u32 * 3) + f64::from(subject.0) / 8.0);
            let entries = PlayerEntries {
                health: tick as f32,
                shared_flags: tick as u8 & 2,
                ..PlayerEntries::default()
            };
            let first = PlayerSpawn {
                viewer: ViewerId(subject.0),
                uuid: Uuid::from_u128(subject.0.into()),
                ..spawn_at(0.0)
            };
            let news = match tick {
                0 => vec![PlayerData::Spawn(first)],
                _ => vec![PlayerData::Pose(at), PlayerData::Entries(entries)],
            };
            news.into_iter().map(move |data| SubjectEvent {
                subject,
                event: EntityEvent::Data(data.into()),
            })
        });
        let delta = TileDelta {
            tile: TileKey::new(0, 0, 0),
            events: events.collect(),
        };
        codec.apply(tick, &delta);
        codec.write_news(tick, &mut table);
    }
    for &subject in &subjects {
        codec.write_removal(subject, &mut table);
    }
    let mut rows = table.take_batch(&mut vec![0]).table;
    push_chat(&mut rows);
    rows
}

fn push_chat(rows: &mut RowTable) {
    let chat = sprite_chat();
    rows.push(|bytes| {
        bytes.put_u32(chat.len() as u32);
        bytes.extend_from_slice(&chat);
    });
}

fn picks_of(viewer: usize, rows: u32) -> Vec<u32> {
    let is_picked = |row: &u32| !(*row as usize / 3 + viewer).is_multiple_of(4);
    match viewer {
        0..9 => (0..rows)
            .rev()
            .filter(is_picked)
            .chain([rows - 1])
            .collect(),
        9..12 => (0..rows).filter(is_picked).step_by(9).collect(),
        _ => (0..rows).filter(is_picked).collect(),
    }
}

fn dispatched_crowd(crowd: &[i32], table: RowTable, is_batched: bool) -> Dispatched {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(700).unwrap();
    let native = EndpointProfile::NATIVE.protocol();
    let mut clients: Vec<_> = crowd
        .iter()
        .copied()
        .chain([native, native, 769])
        .map(|protocol| spawn_playing_client(&mut world, &runtime, protocol))
        .collect();
    let connections: Vec<Entity> = clients.iter().map(|&(connection, _)| connection).collect();

    let mut picks = Vec::new();
    let mut parts = Vec::new();
    for (viewer, &connection) in connections.iter().enumerate() {
        world.entity_mut(connection).insert(ConnectionState::Game);
        let session = mock_connection::register_player(&mut world, connection, dim).1;
        let start = picks.len() as u32;
        picks.extend(picks_of(viewer, table.rows().len() as u32));
        parts.push((session, start..picks.len() as u32));
    }
    let batch = RowBatch { table, picks };
    let bundle = gained(&mut codec_after(vec![vec![PlayerData::Spawn(spawn_at(
        0.5,
    ))]]));
    let numbers = [(); 2].map(|()| {
        let mut pending = world.resource_mut::<PendingConnections>();
        pending.batches.hold(batch.clone())
    });
    for (session, picks) in parts {
        let crowd = |number| {
            if is_batched {
                let picks = picks.clone();
                let crowd = CrowdPicks {
                    batch: number,
                    picks,
                };
                return vec![
                    PacketPayload::Replication(vec![bundle.clone()]),
                    PacketPayload::Crowd(crowd),
                ];
            }
            let rows = batch.picks(&picks).iter();
            let rows = rows.flat_map(|&row| batch.table.row(row));
            let bytes: Vec<u8> = bundle.iter().chain(rows).copied().collect();
            [vec![bytes.into()], Vec::new()]
                .map(PacketPayload::Replication)
                .into()
        };
        for data in numbers.map(crowd).into_iter().flatten() {
            world.write_message(OutboundPlayerPacket {
                target: PacketTarget::SinglePlayer(session),
                data,
            });
        }
    }
    mock_connection::run_system(&mut world, bridge_outbound);
    let (left, peer) = clients.pop().unwrap();
    leave(&mut world, &runtime, left, peer);
    dispatched(world, &runtime, &connections, clients)
}

#[test]
fn a_crowd_batch_gives_each_client_the_bytes_of_its_own_rows() {
    let of_each = dispatched_crowd(&CROWD, crowd_rows(), false);
    assert!(
        of_each
            .sessions
            .iter()
            .any(|session| !session.contains("degraded=0 ")),
        "{:?}",
        of_each.sessions
    );
    let alone = dispatched_crowd(&CROWD, crowd_rows(), true);
    ComputeTaskPool::get_or_init(|| -> TaskPool { TaskPoolBuilder::new().num_threads(4).build() });
    let pooled = dispatched_crowd(&CROWD, crowd_rows(), true);

    for (name, batched) in [("alone", alone), ("pooled", pooled)] {
        assert_eq!(batched.sessions, of_each.sessions, "{name}");
        assert_eq!(batched.telemetry, of_each.telemetry, "{name}");
        assert!(batched.wires == of_each.wires, "{name}");
    }
}

#[test]
fn a_crowd_table_cut_between_the_lanes_gives_the_bytes_and_the_counters_of_the_whole() {
    const LANES: usize = 4;
    const ONE_VERSION: [i32; 12] = [769; 12];

    let mut table = RowTable::default();
    for row in crowd_rows().rows() {
        let len = table.rows().len();
        if len > 0 && len.is_multiple_of(16) {
            push_chat(&mut table);
        }
        table.push(|bytes| bytes.extend_from_slice(row));
    }
    while !table.rows().len().is_multiple_of(16 * LANES) {
        push_chat(&mut table);
    }

    let of_each = dispatched_crowd(&ONE_VERSION, table.clone(), false);
    let degraded = of_each
        .sessions
        .iter()
        .filter(|session| !session.contains("degraded=0 "));
    assert_eq!(degraded.count(), ONE_VERSION.len());
    let alone = dispatched_crowd(&ONE_VERSION, table.clone(), true);
    ComputeTaskPool::get_or_init(|| -> TaskPool {
        TaskPoolBuilder::new().num_threads(LANES).build()
    });
    let pooled = dispatched_crowd(&ONE_VERSION, table.clone(), true);

    for (name, batched) in [("alone", alone), ("pooled", pooled)] {
        assert_eq!(batched.sessions, of_each.sessions, "{name}");
        assert_eq!(batched.telemetry, of_each.telemetry, "{name}");
        assert!(batched.wires == of_each.wires, "{name}");
    }
}

#[test]
fn forms_made_on_the_pool_give_the_same_dispatch() {
    let alone = dispatched_broadcasts();
    ComputeTaskPool::get_or_init(|| -> TaskPool { TaskPoolBuilder::new().num_threads(4).build() });
    let pooled = dispatched_broadcasts();

    assert!(
        pooled == alone,
        "{:?}\n{:?}",
        pooled.sessions,
        alone.sessions
    );
    let chat_forms = CHATS_IN_A_RUN * 5;
    let block_event_forms = 2;
    assert_eq!(
        pooled.telemetry.shared_frames_total,
        CHAT_RUNS * (chat_forms + block_event_forms)
    );
    assert!(holds(&last_body(&pooled.wires[3]), b"Goodbye."));
    for lost in ["dropped=", "degraded="] {
        let none = format!("{lost}0 ");
        assert!(
            pooled
                .sessions
                .iter()
                .any(|session| !session.contains(&none)),
            "{lost} {:?}",
            pooled.sessions
        );
    }
}

fn dispatched_uneven() -> Dispatched {
    const BUSY: usize = 7;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let native = EndpointProfile::NATIVE.protocol();
    let clients: Vec<_> = [769, 775, native]
        .into_iter()
        .cycle()
        .take(BUSY * 6)
        .map(|protocol| spawn_playing_client(&mut world, &runtime, protocol))
        .collect();
    let (left, peer) = spawn_playing_client(&mut world, &runtime, 769);
    let connections: Vec<Entity> = clients
        .iter()
        .map(|&(connection, _)| connection)
        .chain([left])
        .collect();
    let bundles = gained_by_each(connections.len());
    for (at, (&connection, bundles)) in connections.iter().zip(bundles).enumerate() {
        if at % BUSY == 0 {
            for bundle in bundles.into_iter().take(GAINS as usize - at) {
                let mut queue = world.get_mut::<OutboundQueue>(connection).unwrap();
                queue.push_queued(QueuedPacket::Records(vec![bundle]));
                enqueue(&mut world, connection, 1);
            }
        } else if at % BUSY < 3 {
            enqueue(&mut world, connection, 1);
        }
    }
    let kicked = connections[BUSY * 2];
    let mut queue = world.get_mut::<OutboundQueue>(kicked).unwrap();
    queue.push_queued(queued_kick());
    leave(&mut world, &runtime, left, peer);
    dispatched(world, &runtime, &connections, clients)
}

#[test]
fn a_few_busy_connections_between_idle_ones_give_the_same_dispatch_on_the_pool() {
    let alone = dispatched_uneven();
    ComputeTaskPool::get_or_init(|| -> TaskPool { TaskPoolBuilder::new().num_threads(4).build() });
    let pooled = dispatched_uneven();

    assert!(alone.wires.iter().any(|wire| wire.len() > 4096));
    assert!(
        pooled == alone,
        "{:?}\n{:?}",
        pooled.sessions,
        alone.sessions
    );
}

const GAINED: EntityId = EntityId(2);

fn codec_after(events: Vec<Vec<PlayerData>>) -> EntityCodec {
    let mut codec = EntityCodec::default();
    for (tick, events) in (0..).zip(events) {
        report(&mut codec, tick, events);
    }
    codec
}

fn report(codec: &mut EntityCodec, tick: u64, events: Vec<PlayerData>) {
    let events = events.into_iter().map(|data| SubjectEvent {
        subject: GAINED,
        event: EntityEvent::Data(data.into()),
    });
    let delta = TileDelta {
        tile: TileKey::new(0, 0, 0),
        events: events.collect(),
    };
    codec.apply(tick, &delta);
    codec.write_news(tick, &mut CrowdTable::default());
}

fn gained(codec: &mut EntityCodec) -> Bytes {
    let mut table = CrowdTable::default();
    codec.write_spawn(GAINED, &mut table);
    table.spawn(GAINED).unwrap().clone()
}

const GAINING: [i32; 6] = [769, 769, 775, 775, PROTOCOL_26_3, PROTOCOL_26_3];

fn delivered(gained: [Bytes; GAINING.len()]) -> (Vec<Vec<u8>>, Vec<String>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let mut clients = Vec::new();
    for (protocol, bundle) in GAINING.into_iter().zip(gained) {
        let (connection, peer) = spawn_playing_client(&mut world, &runtime, protocol);
        let mut queue = world.get_mut::<OutboundQueue>(connection).unwrap();
        queue.push_queued(QueuedPacket::Payload(PacketPayload::Replication(vec![
            bundle,
        ])));
        clients.push((connection, peer));
    }
    let mut wires = Vec::new();
    let log = log_of(|| {
        run_dispatch(&mut world);
        for (connection, mut peer) in clients {
            world.despawn(connection);
            let mut wire = Vec::new();
            runtime.block_on(peer.read_to_end(&mut wire)).unwrap();
            wires.push(wire);
        }
    });
    let sessions = log.lines().filter(|line| line.contains(SESSION_ENDED));
    (wires, sessions.map(str::to_owned).collect())
}

fn pose(x: f64) -> Pose {
    Pose {
        position: DVec3::new(x, 64.0, 0.5),
        look: Look::default(),
    }
}

fn spawn_at(x: f64) -> PlayerSpawn {
    PlayerSpawn {
        viewer: ViewerId(2),
        uuid: Uuid::from_u128(2),
        pose: pose(x),
        spawn_profile: None,
        attributes: Vec::new(),
        entries: PlayerEntries::default(),
    }
}

#[test]
fn viewers_that_gain_one_player_share_a_bundle_equal_to_a_fresh_one() {
    let entries = PlayerEntries {
        shared_flags: 2,
        health: 7.0,
        ..PlayerEntries::default()
    };
    let mut set = AttributeSet::new();
    let bases = mcrs_minecraft_entity::attribute_bases(EntityType::Player).unwrap();
    assert!(set.set_base(bases, Attribute::MovementSpeed, 0.25).is_ok());
    let speed = AttributeState {
        attribute: Attribute::MovementSpeed,
        instance: set.instance(Attribute::MovementSpeed).cloned(),
    };
    let profile = PlayerProfile {
        username: "Bob".to_owned(),
        properties: ProfileProperties::default(),
    };
    let changes = [
        PlayerData::Entries(entries),
        PlayerData::Attribute(speed),
        PlayerData::SpawnProfile(Some(profile)),
        PlayerData::Pose(pose(1.75)),
        PlayerData::Pose(pose(1.750_01)),
    ];
    let shareable = [769, 775].map(|protocol| {
        let profile = EndpointProfile::of(protocol).unwrap();
        Selector::default().select(profile).unwrap()
    });

    let mut history = vec![vec![PlayerData::Spawn(spawn_at(0.5))]];
    let mut codec = codec_after(history.clone());
    for (tick, change) in (1..).zip(changes.map(Some).into_iter().chain([None])) {
        let bundle = gained(&mut codec);
        for transform in &shareable {
            let subjects = Transform::subjects(&bundle);
            let is_shared = transform.shares_records(&bundle, subjects);
            assert!(is_shared, "one translation, {tick}");
        }
        let fresh = GAINING.map(|_| gained(&mut codec_after(history.clone())));
        assert_eq!(
            delivered(GAINING.map(|_| bundle.clone())),
            delivered(fresh),
            "{tick}"
        );

        if let Some(change) = change {
            report(&mut codec, tick, vec![change.clone()]);
            history.push(vec![change]);
        }
    }
}

struct PlayingClients {
    runtime: Runtime,
    world: World,
    clients: Vec<(Entity, TcpStream)>,
    connections: Vec<Entity>,
}

fn six_playing_clients() -> PlayingClients {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let native = EndpointProfile::NATIVE.protocol();
    let clients: Vec<_> = [769, 774, native, 769, 774, native]
        .map(|protocol| spawn_playing_client(&mut world, &runtime, protocol))
        .into();
    let connections: Vec<Entity> = clients.iter().map(|&(connection, _)| connection).collect();
    for &connection in &connections {
        world.entity_mut(connection).insert(ConnectionState::Game);
    }
    PlayingClients {
        runtime,
        world,
        clients,
        connections,
    }
}

fn dispatched_own_packets(
    copy: impl Fn(&Bytes) -> Bytes,
    send: impl Fn(&mut World, &[(Entity, Bytes)]),
) -> Dispatched {
    let PlayingClients {
        runtime,
        mut world,
        clients,
        connections,
    } = six_playing_clients();
    let packet = Bytes::from(hover_chat(&"long ".repeat(300)));
    let packets: Vec<(Entity, Bytes)> = connections
        .iter()
        .map(|&connection| (connection, copy(&packet)))
        .collect();
    send(&mut world, &packets);
    dispatched(world, &runtime, &connections, clients)
}

fn queue_apart(world: &mut World, packets: &[(Entity, Bytes)]) {
    for (connection, packet) in packets {
        let mut queue = world.get_mut::<OutboundQueue>(*connection).unwrap();
        queue.push_queued(queued(PacketPayload::OwnEntityState(packet.clone())));
    }
}

fn send_through_bridge(world: &mut World, packets: &[(Entity, Bytes)]) {
    let dim = world.spawn_empty().id();
    for (connection, packet) in packets {
        let (_, session) = mock_connection::register_player(world, *connection, dim);
        world.write_message(OutboundPlayerPacket {
            target: PacketTarget::SinglePlayer(session),
            data: PacketPayload::OwnEntityState(packet.clone()),
        });
    }
    mock_connection::run_system(world, bridge_outbound);
}

#[test]
fn equal_packets_sent_to_each_player_apart_are_translated_once_for_each_version() {
    let copied = |packet: &Bytes| Bytes::copy_from_slice(packet);
    let apart = dispatched_own_packets(copied, queue_apart);
    let shared = [
        dispatched_own_packets(Bytes::clone, queue_apart),
        dispatched_own_packets(copied, send_through_bridge),
    ];
    let frames = |dispatched: &Dispatched| {
        let telemetry = &dispatched.telemetry;
        (
            telemetry.shared_frames_total,
            telemetry.framed_appends_total,
        )
    };
    assert_eq!(frames(&apart), (0, 0));
    for shared in shared {
        assert_eq!(frames(&shared), (3, 6));
        assert_eq!(shared.wires, apart.wires);
    }
}

fn scenery(entity: i32) -> [Bytes; 6] {
    let packet = |id: i32, parts: &[&[u8]]| {
        let mut bytes = Vec::new();
        VarInt(id).encode(&mut bytes).unwrap();
        bytes.extend(parts.concat());
        Bytes::from(bytes)
    };
    let mut id = Vec::new();
    VarInt(entity).encode(&mut id).unwrap();
    let mut kind = Vec::new();
    VarInt(EntityType::Zombie as i32).encode(&mut kind).unwrap();
    let data = packet(play_clientbound::SET_ENTITY_DATA, &[&id, &[20, 1, 5, 0xFF]]);
    let bundle = packet(play_clientbound::BUNDLE_DELIMITER, &[]);
    [
        bundle.clone(),
        packet(
            play_clientbound::ADD_ENTITY,
            &[&id, &[0; 16], &kind, &[0; 29]],
        ),
        data.clone(),
        bundle,
        Bytes::from(hover_chat("later")),
        data,
    ]
}

fn dispatched_scenery(
    send: impl Fn(&[PlayerSession], &[Bytes]) -> Vec<(PacketTarget, Bytes)>,
) -> Dispatched {
    let PlayingClients {
        runtime,
        mut world,
        clients,
        connections,
    } = six_playing_clients();
    let dim = world.spawn_empty().id();
    let sessions: Vec<PlayerSession> = connections
        .iter()
        .map(|&connection| mock_connection::register_player(&mut world, connection, dim).1)
        .collect();
    for (target, packet) in send(&sessions, &scenery(77)) {
        world.write_message(OutboundPlayerPacket {
            target,
            data: PacketPayload::OwnEntityState(Bytes::copy_from_slice(&packet)),
        });
    }
    mock_connection::run_system(&mut world, bridge_outbound);
    dispatched(world, &runtime, &connections, clients)
}

fn dispatched_scenery_in_passes() -> Dispatched {
    let PlayingClients {
        runtime,
        mut world,
        clients,
        connections,
    } = six_playing_clients();
    let dim = world.spawn_empty().id();
    let sessions: Vec<PlayerSession> = connections
        .iter()
        .map(|&connection| mock_connection::register_player(&mut world, connection, dim).1)
        .collect();
    let mut bridge = IntoSystem::into_system(bridge_outbound);
    bridge.initialize(&mut world);
    for session in sessions {
        for packet in scenery(77) {
            world.write_message(OutboundPlayerPacket {
                target: PacketTarget::SinglePlayer(session),
                data: PacketPayload::OwnEntityState(packet),
            });
        }
        let _ = bridge.run((), &mut world);
        bridge.apply_deferred(&mut world);
        run_dispatch(&mut world);
    }
    dispatched(world, &runtime, &connections, clients)
}

#[test]
fn the_entities_of_a_plugin_are_framed_once_for_each_version_that_keeps_only_their_type() {
    let to = |sessions: &[PlayerSession]| PacketTarget::PlayerSet(sessions.into());
    let together = dispatched_scenery(|sessions, packets| {
        let packets = packets.iter().cloned();
        packets.map(|packet| (to(sessions), packet)).collect()
    });
    let one_by_one = dispatched_scenery(|sessions, packets| {
        let runs = sessions.chunks(1).flat_map(|session| {
            let packets = packets.iter().cloned();
            packets.map(|packet| (to(session), packet))
        });
        runs.collect()
    });
    let apart = dispatched_scenery(|sessions, packets| {
        let packets = packets.iter().flat_map(|packet| {
            let sessions = sessions.chunks(1);
            sessions.map(|session| (to(session), packet.clone()))
        });
        packets.collect()
    });
    let (run, chat, later) = (4 * 4, 6, 2);
    for shared in [together, one_by_one] {
        assert_eq!(shared.telemetry.framed_appends_total, run + chat + later);
        assert_eq!(shared.wires, apart.wires);
    }
    let in_passes = dispatched_scenery_in_passes();
    assert_eq!(in_passes.telemetry.shared_frames_total, 2 * 4);
    assert_eq!(in_passes.telemetry.framed_appends_total, 2 * 4);
    assert_eq!(in_passes.wires, apart.wires);
}

fn closed_pool() -> mpsc::Sender<()> {
    let pool = AsyncComputeTaskPool::get_or_init(|| -> TaskPool {
        TaskPoolBuilder::new().num_threads(1).build()
    });
    let (open, gate) = mpsc::channel();
    pool.spawn(async move {
        let _ = gate.recv();
    })
    .detach();
    open
}

fn flush_made_frame(world: &mut World) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let woken = world.resource::<TickWake>().wait(deadline);
    assert_eq!(woken, Some(Woken::Muxer));
    run_pending_flush(world);
}

fn long_chat() -> QueuedPacket {
    QueuedPacket::Encoded(EncodedPacket {
        kind: PacketKind::Other,
        life: PacketLife::Dispatch,
        packet: plain_chat(&"long ".repeat(100)).into(),
    })
}

fn push(world: &mut World, connection: Entity, packet: QueuedPacket) {
    let mut queue = world.get_mut::<OutboundQueue>(connection).unwrap();
    queue.push_queued(packet);
}

#[test]
fn packets_behind_a_waiting_frame_keep_their_order_while_another_connection_goes_on() {
    let mut world = build_bridge_world();
    world.init_resource::<TickWake>();
    let gate = closed_pool();
    let (waiting, mut waiting_rx) = spawn_mock_connection(&mut world);
    let (other, mut other_rx) = spawn_mock_connection(&mut world);
    let PacketPayload::ChunkLoad { packet, .. } = chunk_load(&[0x80; 2000]) else {
        unreachable!("chunk_load makes a ChunkLoad");
    };
    let event = |x| QueuedPacket::Payload(payload_of(&Wire::Event(x)));
    push(&mut world, waiting, event(1));
    push(&mut world, waiting, QueuedPacket::Column(packet));
    push(&mut world, waiting, event(2));

    for tick in 0..3 {
        push(&mut world, waiting, event(3 + tick));
        push(&mut world, other, event(tick));
        world.run_system_cached(dispatch_encode).unwrap();
        assert_eq!(
            wire_of(&received_frames(&mut other_rx)),
            [Wire::Event(tick)]
        );
    }
    assert_eq!(wire_of(&received_frames(&mut waiting_rx)), [Wire::Event(1)]);
    drop(gate);
    flush_made_frame(&mut world);

    let mut frames = received_frames(&mut waiting_rx);
    assert_eq!(frames.remove(0).id, ClientboundLevelChunkWithLight::ID);
    assert_eq!(
        wire_of(&frames),
        (2..6).map(Wire::Event).collect::<Vec<_>>()
    );
    let telemetry = world.resource::<BridgeTelemetry>();
    assert_eq!(telemetry.packets.get(PacketKind::Chunk), 1);
    assert_eq!(telemetry.framed_appends_total, 1);
    assert_eq!(telemetry.frame_waits_total, 1);
}

#[test]
fn a_finished_frame_visits_only_the_connection_that_waits_for_it() {
    let mut world = build_bridge_world();
    world.init_resource::<TickWake>();
    let mut waiting = Vec::new();
    for data in [[0x80; 2000], [0x81; 2000]] {
        let gate = closed_pool();
        let (connection, frames) = spawn_mock_connection(&mut world);
        let PacketPayload::ChunkLoad { packet, .. } = chunk_load(&data) else {
            unreachable!("chunk_load makes a ChunkLoad");
        };
        push(&mut world, connection, QueuedPacket::Column(packet));
        world.run_system_cached(dispatch_encode).unwrap();
        waiting.push((gate, connection, frames));
    }
    let state = |world: &World, connection| {
        let queue = world.get::<OutboundQueue>(connection).unwrap();
        (queue.total_len(), queue.write_time())
    };
    let (gate, second, mut second_frames) = waiting.pop().unwrap();
    let (first_gate, first, mut first_frames) = waiting.pop().unwrap();
    let before = state(&world, second);

    drop(first_gate);
    flush_made_frame(&mut world);
    assert_eq!(state(&world, first).0, 0);
    assert_eq!(received_frames(&mut first_frames).len(), 1);
    assert_eq!(state(&world, second), before);

    drop(gate);
    flush_made_frame(&mut world);
    assert_eq!(received_frames(&mut second_frames).len(), 1);
}

fn enter_level_of_two_heights(world: &mut World, connection: Entity, heights: [i32; 2]) {
    let mut types = Vec::new();
    ("minecraft:dimension_type", VarInt(2))
        .encode(&mut types)
        .unwrap();
    for height in heights {
        ("minecraft:level", true).encode(&mut types).unwrap();
        types.push(10);
        for (key, value) in [("min_y", 0), ("height", height)] {
            types.push(3);
            types.put_u16(key.len() as u16);
            types.put_slice(key.as_bytes());
            types.put_i32(value);
        }
        types.push(0);
    }
    let mut connection = world.get_mut::<ServerSideConnection>(connection).unwrap();
    let mut loan = TransformLoan::of(0);
    connection.raw.lend_transform(&mut loan);
    let Transform::Translated(_, session, _) = loan.transform() else {
        unreachable!("an older client has a translated session");
    };
    session
        .shared
        .registries
        .read_dimension_types(&types)
        .unwrap();
    session.shared.registries.biome_count = Some(1);
    session.shared.level_min_y = Some(0);
    session.shared.level_height = Some(heights[0]);
    connection.raw.end_loan(&mut loan);
}

#[test]
fn a_column_behind_a_respawn_is_framed_in_order_for_the_new_level() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    let (connection, mut peer) = spawn_playing_client(&mut world, &runtime, 769);
    enter_level_of_two_heights(&mut world, connection, [256, 0]);
    let PacketPayload::ChunkLoad { packet, .. } = chunk_load(&[]) else {
        unreachable!("chunk_load makes a ChunkLoad");
    };
    let respawn = PacketPayload::Respawn(Box::new(ClientboundRespawn {
        player_spawn_info: PlayerSpawnInfo::new(
            Id::checked(1, 2).unwrap(),
            OVERWORLD.into(),
            GameMode::Survival,
        ),
        data_to_keep: KeptPlayerData::new(),
    }));
    push(&mut world, connection, QueuedPacket::Payload(respawn));
    push(&mut world, connection, QueuedPacket::Column(packet));
    push(&mut world, connection, long_chat());

    run_dispatch(&mut world);

    let telemetry = *world.resource::<BridgeTelemetry>();
    assert_eq!(telemetry.framed_appends_total, 1);
    world.despawn(connection);
    let mut wire = Vec::new();
    runtime.block_on(peer.read_to_end(&mut wire)).unwrap();
    let bodies = bodies(&wire);
    let [.., respawn, column, chat] = &bodies[..] else {
        panic!("{} packets reached the client", bodies.len());
    };
    assert!(holds(respawn, b"minecraft:overworld"));
    assert!(column.starts_with(&[0; 8]));
    assert!(holds(chat, b"long long"));
}

#[test]
fn a_kick_behind_a_waiting_frame_still_sends_its_text() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    world.init_resource::<TickWake>();
    let gate = closed_pool();
    let clients = [(); 2].map(|()| spawn_playing_client(&mut world, &runtime, 769));
    let chat = long_chat();
    for &(connection, _) in &clients {
        push(&mut world, connection, chat.clone());
        push(&mut world, connection, queued_kick());
    }

    world.run_system_cached(dispatch_encode).unwrap();
    assert_eq!(ends(&world), []);
    drop(gate);
    flush_made_frame(&mut world);

    assert_eq!(ends(&world), [(DisconnectCause::Kicked, 2)]);
    for (connection, mut peer) in clients {
        assert!(world.get_entity(connection).is_err());
        let mut wire = Vec::new();
        runtime.block_on(peer.read_to_end(&mut wire)).unwrap();
        assert!(holds(&last_body(&wire), b"Goodbye."));
    }
    let telemetry = world.resource::<BridgeTelemetry>();
    assert_eq!(telemetry.framed_appends_total, 2);
}

#[test]
fn crowd_rows_reach_a_connection_that_waited_over_a_later_dispatch() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut world = build_bridge_world();
    world.init_resource::<TickWake>();
    let gate = closed_pool();
    let [waiting, chatting, prompt, later_client] =
        [(); 4].map(|()| spawn_playing_client(&mut world, &runtime, 769));
    let chat = long_chat();
    push(&mut world, waiting.0, chat.clone());
    push(&mut world, chatting.0, chat);
    let table = crowd_rows();
    let rows = table.rows().len() as u32;
    let batch = RowBatch {
        table,
        picks: (0..rows).collect(),
    };
    let hold = |world: &mut World, connections: &[Entity]| {
        let mut pending = world.resource_mut::<PendingConnections>();
        let number = pending.batches.hold(batch.clone());
        for &connection in connections {
            let picks = CrowdPicks {
                batch: number,
                picks: 0..rows,
            };
            push(world, connection, QueuedPacket::Crowd(picks));
        }
        world.run_system_cached(dispatch_encode).unwrap();
        number
    };
    let is_held = |world: &World, number| {
        let pending = world.resource::<PendingConnections>();
        pending.batches.get(number).is_some()
    };

    let named = hold(&mut world, &[waiting.0, prompt.0]);
    let later = hold(&mut world, &[later_client.0]);
    assert!(is_held(&world, named));
    assert!(!is_held(&world, later));
    drop(gate);
    flush_made_frame(&mut world);
    assert!(!is_held(&world, named));

    let [waited, prompt] = [waiting, prompt].map(|(connection, mut peer)| {
        world.despawn(connection);
        let mut wire = Vec::new();
        runtime.block_on(peer.read_to_end(&mut wire)).unwrap();
        bodies(&wire)
    });
    let is_chat = |body: &Vec<u8>| holds(body, b"long long");
    assert_eq!(waited.iter().filter(|body| is_chat(body)).count(), 1);
    let waited: Vec<_> = waited.into_iter().filter(|body| !is_chat(body)).collect();
    assert_eq!(waited, prompt);
}
