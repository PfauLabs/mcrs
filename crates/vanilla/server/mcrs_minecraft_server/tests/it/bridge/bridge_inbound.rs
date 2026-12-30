use crate::mock_connection;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::message::MessageRegistry;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, TaskPool, TaskPoolBuilder};
use bytes::Bytes;
use mcrs_minecraft_engine_bridge::{DimInputs, OutboundQueue, bridge_inbound};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_connection::BridgeTelemetry;
use mcrs_minecraft_engine_connection::run_event_loop;
use mcrs_minecraft_engine_connection::{InboundPacketRate, InboundRateLimit};
use mcrs_minecraft_engine_connection::{NetworkPlugin, ServerSideConnection};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_move_validate::{Disconnect, Verdict};
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network::{InboundSender, ReceivedPacket};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::login::ClientboundLoginDisconnect;
use mcrs_minecraft_protocol::login::ServerboundHello;
use mcrs_minecraft_protocol::table::{Row, configuration_serverbound, login_serverbound, row_of};
use mcrs_minecraft_protocol::{Encode, VarInt};
use mcrs_minecraft_protocol::{configuration, game};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundEditBook, ServerboundMovePlayerPos, ServerboundSetCreativeModeSlot,
};
use mcrs_minecraft_protocol_serverbound::table::game_serverbound;

use std::net::{Ipv4Addr, SocketAddrV4};

use std::time::{Duration, Instant};

fn build_inbound_world() -> World {
    let mut world = World::new();
    MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
    world.init_resource::<DimInputs>();
    world.init_resource::<mcrs_minecraft_engine_packet_events::UnobservedPackets>();
    world.init_resource::<BridgeTelemetry>();
    world.insert_resource(
        PacketDispatcher::serverbound().with_play(mcrs_minecraft_engine_edge::GAME_SERVERBOUND),
    );
    world
}

fn spawn_ingame_connection(world: &mut World) -> (Entity, InboundSender) {
    let (raw, _outgoing_rx, inbound_tx) = mock_connection::make_mock_raw_connection_full();
    let entity = world
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            ConnectionState::Game,
            InboundPacketRate::default(),
            OutboundQueue::default(),
        ))
        .id();
    (entity, inbound_tx)
}

fn make_received_packet(seq: u32) -> ReceivedPacket {
    frame(keep_alive_row(), &i64::from(seq).to_be_bytes())
}

fn run_inbound(world: &mut World) {
    mock_connection::run_system(world, bridge_inbound);
}

#[derive(Resource, Default)]
struct EventCounter {
    count: usize,
}

#[test]
fn bridge_inbound_emits_received_packet_event() {
    let mut world = build_inbound_world();
    world.init_resource::<EventCounter>();

    world.add_observer(
        |_ev: On<Received<game::ServerboundKeepAlive>>,
         mut counter: bevy_ecs::system::ResMut<EventCounter>| {
            counter.count += 1;
        },
    );

    let dim_a = Entity::from_raw_u32(10).expect("nonzero");
    let dim_b = Entity::from_raw_u32(11).expect("nonzero");

    let (socket_a, mut tx_a) = spawn_ingame_connection(&mut world);
    let (socket_b, mut tx_b) = spawn_ingame_connection(&mut world);

    mock_connection::register_player(&mut world, socket_a, dim_a);
    mock_connection::register_player(&mut world, socket_b, dim_b);

    tx_a.try_send(make_received_packet(1)).unwrap();
    tx_b.try_send(make_received_packet(2)).unwrap();

    run_inbound(&mut world);

    let counter = world.resource::<EventCounter>();
    assert_eq!(
        counter.count, 2,
        "bridge_inbound must emit one typed event per drained packet"
    );
}

fn connected_player(world: &mut World) -> (Entity, InboundSender) {
    let dim = Entity::from_raw_u32(10).expect("nonzero");
    let (socket, tx) = spawn_ingame_connection(world);
    mock_connection::register_player(world, socket, dim);
    (socket, tx)
}

fn arrive(world: &mut World, tx: &mut InboundSender, arrival: Instant, count: u32) {
    for seq in 0..count {
        let mut packet = make_received_packet(seq);
        packet.timestamp = arrival;
        tx.try_send(packet).unwrap();
    }
    run_inbound(world);
}

#[test]
fn a_burst_of_100_packets_after_a_stall_of_3_seconds_keeps_the_connection() {
    for limit in [InboundRateLimit::default(), InboundRateLimit(50)] {
        let mut world = build_inbound_world();
        world.insert_resource(limit);
        let (socket, mut tx) = connected_player(&mut world);
        let start = Instant::now();

        arrive(&mut world, &mut tx, start, 20);
        arrive(&mut world, &mut tx, start + Duration::from_secs(3), 100);
        arrive(&mut world, &mut tx, start + Duration::from_secs(4), 1);

        assert!(
            world.get::<ServerSideConnection>(socket).is_some(),
            "MVC-INV-008: {limit:?}"
        );
        assert_eq!(
            world
                .resource::<BridgeTelemetry>()
                .disconnects
                .get(DisconnectCause::Flood),
            0
        );
    }
}

#[test]
fn a_rate_above_the_limit_ends_the_connection() {
    let mut world = build_inbound_world();
    world.insert_resource(InboundRateLimit(50));
    let (socket, mut tx) = connected_player(&mut world);
    let start = Instant::now();

    for second in 0..3 {
        arrive(
            &mut world,
            &mut tx,
            start + Duration::from_secs(second),
            100,
        );
    }
    assert!(world.get::<ServerSideConnection>(socket).is_some());
    arrive(&mut world, &mut tx, start + Duration::from_secs(3), 1);

    assert!(
        world.get_entity(socket).is_err(),
        "MVC-VAN-019: the average of the third second is 57.8"
    );
    assert_eq!(
        world
            .resource::<BridgeTelemetry>()
            .disconnects
            .get(DisconnectCause::Flood),
        1
    );
}

fn delivered_payloads(world: &World, dim: Entity) -> Vec<bytes::Bytes> {
    world
        .resource::<DimInputs>()
        .serverbound(dim)
        .iter()
        .map(|packet| packet.data.clone())
        .collect()
}

#[test]
fn the_packets_of_a_joining_player_wait_in_the_socket_until_it_is_in_the_dimension() {
    for before_entry in [Place::Preparing, Place::Joining] {
        packets_wait_until_in_the_dimension(before_entry);
    }
}

fn packets_wait_until_in_the_dimension(before_entry: fn(Entity) -> Place) {
    let mut world = build_inbound_world();
    let dim = Entity::from_raw_u32(10).expect("nonzero");
    world.resource_mut::<DimInputs>().insert(dim);
    let (socket, mut tx) = spawn_ingame_connection(&mut world);
    let (player, _) = mock_connection::register_player_at(&mut world, socket, before_entry(dim));
    let mut payloads = Vec::new();
    for packet in (0..).map(make_received_packet) {
        let payload = packet.payload.clone();
        if tx.try_send(packet).is_err() {
            break;
        }
        payloads.push(payload);
    }

    run_inbound(&mut world);
    assert!(
        tx.try_send(make_received_packet(0)).is_err(),
        "the full queue of the socket holds the peer back"
    );
    assert!(delivered_payloads(&world, dim).is_empty());

    world
        .get_mut::<SessionPlacement>(player)
        .unwrap()
        .set(Place::InDim(dim));
    run_inbound(&mut world);
    assert_eq!(delivered_payloads(&world, dim), payloads);
    assert!(world.get_entity(socket).is_ok());
}

#[test]
fn a_peer_that_leaves_while_it_joins_ends_its_connection_behind_unread_packets() {
    for before_entry in [Place::Preparing, Place::Joining] {
        peer_leaves_before_entry(before_entry);
    }
}

fn peer_leaves_before_entry(before_entry: fn(Entity) -> Place) {
    let mut world = build_inbound_world();
    let dim = Entity::from_raw_u32(10).expect("nonzero");
    world.resource_mut::<DimInputs>().insert(dim);
    let (socket, mut tx) = spawn_ingame_connection(&mut world);
    mock_connection::register_player_at(&mut world, socket, before_entry(dim));
    tx.try_send(make_received_packet(0)).unwrap();

    run_inbound(&mut world);
    assert!(world.get_entity(socket).is_ok());

    drop(tx);
    run_inbound(&mut world);
    assert!(world.get_entity(socket).is_err());
}

fn frame(id: i32, payload: &[u8]) -> ReceivedPacket {
    ReceivedPacket {
        timestamp: Instant::now(),
        id,
        payload: bytes::Bytes::copy_from_slice(payload),
        verdict: None,
        sources: 1,
    }
}

fn keep_alive_row() -> i32 {
    row_of(game_serverbound::NAMES, "keep_alive").unwrap()
}

fn row_without_structure() -> i32 {
    game_serverbound::NAMES
        .iter()
        .position(|name| !game_serverbound::TYPED.contains(name))
        .expect("a serverbound game row without a structure") as i32
}

fn game_counts(world: &World) -> &mcrs_minecraft_engine_packet_events::TableCounts {
    world
        .resource::<PacketDispatcher>()
        .counts(ConnectionState::Game)
        .unwrap()
}

#[derive(Resource, Default)]
struct DeliveredIds(Vec<i32>);

fn deliver<R: Row>(id: i32) -> impl Fn(On<Received<R>>, bevy_ecs::system::ResMut<DeliveredIds>) {
    move |_, mut delivered| delivered.0.push(id)
}

#[test]
fn a_failed_decode_is_counted_under_its_packet() {
    let mut world = build_inbound_world();
    let (_short, mut short_tx) = spawn_ingame_connection(&mut world);
    let (_long, mut long_tx) = spawn_ingame_connection(&mut world);
    short_tx
        .try_send(frame(keep_alive_row(), &[0, 0, 0]))
        .unwrap();
    long_tx.try_send(frame(keep_alive_row(), &[0; 9])).unwrap();

    run_inbound(&mut world);

    let counts = game_counts(&world);
    assert_eq!(counts.failures(keep_alive_row() as usize), 2);
    assert_eq!(counts.failures_total(), 2);
    assert_eq!(counts.unknown(), 0);
}

#[test]
fn a_row_without_a_structure_counts_nothing() {
    let mut world = build_inbound_world();
    let (socket, mut tx) = spawn_ingame_connection(&mut world);
    tx.try_send(frame(row_without_structure(), &[5; 12]))
        .unwrap();
    tx.try_send(frame(keep_alive_row(), &7i64.to_be_bytes()))
        .unwrap();

    run_inbound(&mut world);

    assert_eq!(game_counts(&world).failures_total(), 0);
    assert_eq!(game_counts(&world).unknown(), 0);
    assert!(world.entity(socket).contains::<ServerSideConnection>());
}

#[test]
fn each_loop_counts_only_its_own_connections() {
    let mut world = build_inbound_world();
    let (_game, mut game_tx) = spawn_ingame_connection(&mut world);
    let (raw, _outgoing_rx, mut login_tx) = mock_connection::make_mock_raw_connection_full();
    world.spawn((
        ServerSideConnection { raw: Box::new(raw) },
        ConnectionState::Login,
    ));
    let unknown_everywhere = 10_000;
    game_tx.try_send(frame(unknown_everywhere, &[])).unwrap();
    login_tx.try_send(frame(unknown_everywhere, &[])).unwrap();

    run_inbound(&mut world);
    assert_eq!(game_counts(&world).unknown(), 1);
    let login = |world: &World| {
        world
            .resource::<PacketDispatcher>()
            .counts_for(EndpointProfile::NATIVE, ConnectionState::Login)
            .unwrap()
            .unknown()
    };
    assert_eq!(login(&world), 0);

    mock_connection::run_system(&mut world, run_event_loop);
    assert_eq!(login(&world), 1);
    assert_eq!(game_counts(&world).unknown(), 1);
    let configuration = world
        .resource::<PacketDispatcher>()
        .counts(ConnectionState::Configuration)
        .unwrap()
        .unknown();
    assert_eq!(configuration, 0);
}

fn disconnect_reason(state: ConnectionState, body: &[u8]) -> serde_json::Value {
    let body = &mut &body[..];
    match state {
        ConnectionState::Login => {
            serde_json::from_str(ClientboundLoginDisconnect::decode(body).unwrap().reason.0)
                .unwrap()
        }
        ConnectionState::Configuration => serde_json::to_value(
            configuration::ClientboundDisconnect::decode(body)
                .unwrap()
                .reason
                .to_text()
                .unwrap(),
        )
        .unwrap(),
        ConnectionState::Game => serde_json::to_value(
            game::ClientboundDisconnect::decode(body)
                .unwrap()
                .reason
                .to_text()
                .unwrap(),
        )
        .unwrap(),
        ConnectionState::Handshaking | ConnectionState::Status => unreachable!(),
    }
}

#[test]
fn a_malformed_frame_disconnects_its_client_in_the_protocol_of_its_state() {
    let hello = row_of(login_serverbound::NAMES, "hello").unwrap();
    let accept = row_of(game_serverbound::NAMES, "accept_teleportation").unwrap();
    let unknown = configuration_serverbound::NAMES.len() as i32;
    let decoder = "io.netty.handler.codec.DecoderException";
    for (state, sent, disconnect, cause) in [
        (
            ConnectionState::Login,
            frame(hello, &[]),
            ClientboundLoginDisconnect::ID,
            format!("{decoder}: Failed to decode packet 'serverbound/minecraft:hello'"),
        ),
        (
            ConnectionState::Configuration,
            frame(unknown, &[]),
            configuration::ClientboundDisconnect::ID,
            format!("{decoder}: Received unknown packet id {unknown}"),
        ),
        (
            ConnectionState::Game,
            frame(-1, &[]),
            game::ClientboundDisconnect::ID,
            format!("{decoder}: Received unknown packet id -1"),
        ),
        (
            ConnectionState::Game,
            frame(accept, &[1]),
            game::ClientboundDisconnect::ID,
            format!(
                "{decoder}: Failed to decode packet 'serverbound/minecraft:accept_teleportation'"
            ),
        ),
        (
            ConnectionState::Game,
            frame(keep_alive_row(), &[0; 9]),
            game::ClientboundDisconnect::ID,
            format!(
                "{decoder}: java.io.IOException: Packet play/serverbound/minecraft:keep_alive was larger than I expected, found 1 bytes extra whilst reading packet serverbound/minecraft:keep_alive"
            ),
        ),
    ] {
        let mut world = build_inbound_world();
        world.init_resource::<DeliveredIds>();
        world.add_observer(deliver::<game::ServerboundKeepAlive>(keep_alive_row()));
        world.add_observer(deliver::<ServerboundHello<'static>>(hello));
        let (mut raw, mut outgoing, mut tx) = mock_connection::make_mock_raw_connection_full();
        mock_connection::bring_client_to(state, &mut raw, &mut outgoing);
        let socket = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                state,
                InboundPacketRate::default(),
                OutboundQueue::default(),
            ))
            .id();
        tx.try_send(sent).unwrap();

        run_inbound(&mut world);
        mock_connection::run_system(&mut world, run_event_loop);

        assert_eq!(world.resource::<DeliveredIds>().0, [0; 0], "{state:?}");
        assert!(
            world.get_entity(socket).is_err(),
            "{state:?} is still connected"
        );
        let received = crate::mock_connection::received_frames(&mut outgoing);
        let [received] = received.as_slice() else {
            panic!("{state:?}: {received:?}");
        };
        assert_eq!(received.id, disconnect, "{state:?}");
        assert_eq!(
            disconnect_reason(state, &received.body),
            serde_json::json!({
                "translate": "disconnect.genericReason",
                "with": [format!("Internal Exception: {cause}")],
            }),
            "{state:?}"
        );
    }
}

#[test]
fn frames_after_configuration_ack_use_the_configuration_table() {
    let mut world = build_inbound_world();
    world.init_resource::<DeliveredIds>();
    world.add_observer(
        |event: On<Received<game::ServerboundConfigurationAcknowledged>>,
         mut states: bevy_ecs::system::Query<&mut ConnectionState>| {
            *states.get_mut(event.entity).unwrap() = ConnectionState::Configuration;
        },
    );
    world.add_observer(
        |event: On<Received<configuration::ServerboundKeepAlive>>,
         mut delivered: bevy_ecs::system::ResMut<DeliveredIds>| {
            delivered.0.push(event.packet().unwrap().0.payload as i32);
        },
    );
    let (socket, mut tx) = spawn_ingame_connection(&mut world);
    mock_connection::register_player_at(&mut world, socket, Place::Unplaced);
    let acknowledged = game::ServerboundConfigurationAcknowledged::ID;
    let keep_alive = configuration::ServerboundKeepAlive::ID;
    tx.try_send(frame(acknowledged, &[])).unwrap();
    tx.try_send(frame(keep_alive, &7i64.to_be_bytes())).unwrap();

    run_inbound(&mut world);
    mock_connection::run_system(&mut world, run_event_loop);

    assert!(world.entity(socket).contains::<ServerSideConnection>());
    assert_eq!(world.resource::<DeliveredIds>().0, [7]);
    assert_eq!(game_counts(&world).failures_total(), 0);
}

fn var_int(value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(i32::try_from(value).unwrap())
        .encode(&mut bytes)
        .unwrap();
    bytes
}

fn creative_slot_with_custom_data(length: usize) -> Vec<u8> {
    let mut nbt = vec![10, 7, 0, 1, b'a'];
    nbt.extend_from_slice(&i32::try_from(length).unwrap().to_be_bytes());
    nbt.resize(nbt.len() + length, 0);
    nbt.push(0);
    [
        36i16.to_be_bytes().to_vec(),
        var_int(1),
        var_int(1),
        var_int(1),
        var_int(0),
        var_int(0),
        var_int(nbt.len()),
        nbt,
    ]
    .concat()
}

fn edit_book_of(pages: usize) -> Vec<u8> {
    let mut bytes = [var_int(0), var_int(pages)].concat();
    for _ in 0..pages {
        bytes.extend_from_slice(&[1, b'x']);
    }
    bytes.push(0);
    bytes
}

fn plugin_dispatcher(bytes: u64) -> PacketDispatcher {
    let mut app = App::new();
    app.add_plugins(NetworkPlugin {
        address: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into(),
        announce_on_lan: false,
        nbt_budget: NbtBudget {
            bytes,
            tags: 262_144,
        },
        ..Default::default()
    });
    let mut dispatcher = app
        .world_mut()
        .remove_resource::<PacketDispatcher>()
        .expect("the network plugin inserts the dispatcher");
    dispatcher.set_play(mcrs_minecraft_engine_edge::GAME_SERVERBOUND);
    dispatcher
}

#[test]
fn a_packet_past_the_nbt_budget_of_the_plugin_disconnects_and_is_not_delivered() {
    let creative = row_of(game_serverbound::NAMES, "set_creative_mode_slot").unwrap();
    let edit_book = row_of(game_serverbound::NAMES, "edit_book").unwrap();
    let decoder = "io.netty.handler.codec.DecoderException";
    for (budget, id, body, delivered) in [
        (
            33_554_432,
            creative,
            creative_slot_with_custom_data(2_097_148),
            true,
        ),
        (
            1_000_000,
            creative,
            creative_slot_with_custom_data(2_097_148),
            false,
        ),
        (33_554_432, edit_book, edit_book_of(101), false),
    ] {
        let mut world = build_inbound_world();
        world.insert_resource(plugin_dispatcher(budget));
        world.init_resource::<DeliveredIds>();
        world.add_observer(deliver::<ServerboundSetCreativeModeSlot>(creative));
        world.add_observer(deliver::<ServerboundEditBook<'static>>(edit_book));
        let (mut raw, mut outgoing, mut tx) = mock_connection::make_mock_raw_connection_full();
        mock_connection::bring_client_to(ConnectionState::Game, &mut raw, &mut outgoing);
        let socket = world
            .spawn((
                ServerSideConnection { raw: Box::new(raw) },
                ConnectionState::Game,
                InboundPacketRate::default(),
                OutboundQueue::default(),
            ))
            .id();
        tx.try_send(frame(id, &body)).unwrap();

        run_inbound(&mut world);

        let name = game_serverbound::NAMES[id as usize];
        let connected = world.get_entity(socket).is_ok();
        if delivered {
            assert_eq!(world.resource::<DeliveredIds>().0, [id], "{name} {budget}");
            assert!(connected, "{name} {budget} keeps the connection");
            continue;
        }
        assert_eq!(
            world.resource::<DeliveredIds>().0,
            [0; 0],
            "{name} {budget}"
        );
        assert!(!connected, "{name} {budget} is still connected");
        let received = crate::mock_connection::received_frames(&mut outgoing);
        let [received] = received.as_slice() else {
            panic!("{name} {budget}: {received:?}");
        };
        assert_eq!(
            disconnect_reason(ConnectionState::Game, &received.body),
            serde_json::json!({
                "translate": "disconnect.genericReason",
                "with": [format!(
                    "Internal Exception: {decoder}: Failed to decode packet 'serverbound/minecraft:{name}'"
                )],
            }),
            "{name} {budget}"
        );
    }
}

const CROWD: u32 = 1100;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Movement,
    Idle,
    Malformed,
    IllegalMove,
    StateEnd,
    Flood,
    Joining,
    LeftWhileJoining,
    LeftInWorld,
    NoSession,
}

const INPUTS: [Input; 10] = [
    Input::Movement,
    Input::Idle,
    Input::Malformed,
    Input::IllegalMove,
    Input::StateEnd,
    Input::Flood,
    Input::Joining,
    Input::LeftWhileJoining,
    Input::LeftInWorld,
    Input::NoSession,
];

impl Input {
    fn place(self, dim: Entity) -> Option<Place> {
        match self {
            Self::NoSession => None,
            Self::Joining | Self::LeftWhileJoining => Some(Place::Joining(dim)),
            _ => Some(Place::InDim(dim)),
        }
    }

    fn leaves(self) -> bool {
        matches!(self, Self::LeftWhileJoining | Self::LeftInWorld)
    }

    fn packets(self, seq: u32, start: Instant) -> Vec<ReceivedPacket> {
        let movement = |part: u32| {
            let mut body: Vec<u8> = [f64::from(seq), f64::from(part), 0.5]
                .iter()
                .flat_map(|axis| axis.to_be_bytes())
                .collect();
            body.push(1);
            frame(ServerboundMovePlayerPos::ID, &body)
        };
        let refused = |part, verdict| ReceivedPacket {
            verdict: Some(verdict),
            ..movement(part)
        };
        let keep_alive = make_received_packet(seq);
        let ended = frame(game::ServerboundConfigurationAcknowledged::ID, &[]);
        let mut packets = match self {
            Self::Idle => Vec::new(),
            Self::Movement | Self::NoSession | Self::LeftWhileJoining => {
                vec![movement(0), movement(1)]
            }
            Self::Malformed => vec![movement(0), frame(keep_alive_row(), &[0; 9]), movement(1)],
            Self::IllegalMove => vec![
                refused(0, Verdict::Forward),
                refused(1, Verdict::Drop),
                refused(2, Verdict::Disconnect(Disconnect::InvalidPlayerMovement)),
            ],
            Self::StateEnd => vec![movement(0), ended, keep_alive],
            Self::Flood => (0..16).map(movement).collect(),
            Self::Joining | Self::LeftInWorld => vec![movement(0), keep_alive],
        };
        for packet in &mut packets {
            packet.timestamp = start;
        }
        if let (Self::Flood, Some(last)) = (self, packets.last_mut()) {
            last.timestamp = start + Duration::from_secs(1);
        }
        packets
    }
}

#[derive(Debug, PartialEq)]
enum Effect {
    Applied(Entity, &'static str, Bytes),
    Ended(Entity),
}

#[derive(Resource, Default)]
struct Effects(Vec<Effect>);

fn note_applied<R: Row>(event: On<Received<R>>, mut effects: ResMut<Effects>) {
    let name = R::Packet::NAME;
    let applied = Effect::Applied(event.entity, name, event.data().clone());
    effects.0.push(applied);
}

#[derive(Debug, PartialEq)]
struct InboundPass {
    effects: Vec<Effect>,
    routed: Vec<String>,
    ends: Vec<(DisconnectCause, u64)>,
    malformed: u64,
    unread: Vec<Option<usize>>,
    written: Vec<Vec<Bytes>>,
}

fn unread(world: &mut World, socket: Entity) -> Option<usize> {
    let mut connection = world.get_mut::<ServerSideConnection>(socket)?;
    let packets = std::iter::from_fn(|| connection.raw.try_recv().ok().flatten());
    Some(packets.count())
}

fn pass_over_the_crowd(start: Instant) -> InboundPass {
    let mut world = build_inbound_world();
    world.insert_resource(InboundRateLimit(3));
    world.init_resource::<Effects>();
    world.add_observer(note_applied::<ServerboundMovePlayerPos>);
    world.add_observer(note_applied::<game::ServerboundKeepAlive>);
    world.add_observer(note_applied::<game::ServerboundConfigurationAcknowledged>);
    world.add_observer(
        |event: On<Remove<ServerSideConnection>>, mut effects: ResMut<Effects>| {
            effects.0.push(Effect::Ended(event.entity));
        },
    );
    let dim = Entity::from_raw_u32(100_000).unwrap();
    world.resource_mut::<DimInputs>().insert(dim);
    let (mut peers, mut wires, mut sockets) = (Vec::new(), Vec::new(), Vec::new());
    for (seq, input) in (0..CROWD).zip(INPUTS.into_iter().cycle()) {
        let (mut raw, mut outgoing, mut tx) = mock_connection::make_mock_raw_connection_full();
        mock_connection::bring_client_to(ConnectionState::Game, &mut raw, &mut outgoing);
        let connection = ServerSideConnection { raw: Box::new(raw) };
        let socket = world.spawn((connection, ConnectionState::Game)).id();
        if let Some(place) = input.place(dim) {
            mock_connection::register_player_at(&mut world, socket, place);
        }
        for packet in input.packets(seq, start) {
            tx.try_send(packet).unwrap();
        }
        peers.extend((!input.leaves()).then_some(tx));
        wires.push(outgoing);
        sockets.push(socket);
    }

    run_inbound(&mut world);

    let ends = world.resource::<BridgeTelemetry>().disconnects.iter();
    InboundPass {
        ends: ends.filter(|&(_, count)| count > 0).collect(),
        malformed: game_counts(&world).failures_total(),
        routed: world
            .resource::<DimInputs>()
            .serverbound(dim)
            .iter()
            .map(|packet| format!("{packet:?}"))
            .collect(),
        unread: sockets
            .into_iter()
            .map(|socket| unread(&mut world, socket))
            .collect(),
        written: wires
            .iter_mut()
            .map(|wire| {
                let frames = mock_connection::received_frames(wire).into_iter();
                frames.map(|frame| frame.body).collect()
            })
            .collect(),
        effects: world.remove_resource::<Effects>().unwrap().0,
    }
}

#[test]
fn packets_read_on_the_pool_have_the_same_effects_in_the_same_order() {
    let start = Instant::now();
    let alone = pass_over_the_crowd(start);
    ComputeTaskPool::get_or_init(|| -> TaskPool { TaskPoolBuilder::new().num_threads(4).build() });
    let pooled = pass_over_the_crowd(start);

    assert!(pooled == alone, "the pool changed the effects of the input");
    let each = u64::from(CROWD) / INPUTS.len() as u64;
    let mut ends = alone.ends.clone();
    ends.sort_by_key(|&(cause, _)| cause as usize);
    let mut expected = [
        (DisconnectCause::MalformedPacket, each),
        (DisconnectCause::IllegalMove, each),
        (DisconnectCause::Flood, each),
        (DisconnectCause::Internal, 2 * each),
    ];
    expected.sort_by_key(|&(cause, _)| cause as usize);
    assert_eq!(ends, expected);
    let applied = |effect: &&Effect| matches!(effect, Effect::Applied(..));
    assert_eq!(
        alone.effects.iter().filter(applied).count() as u64,
        each * (2 + 1 + 1 + 2 + 15 + 2 + 2)
    );
    assert_eq!(alone.routed.len() as u64, each * (2 + 1 + 1 + 2 + 15 + 2));
}
