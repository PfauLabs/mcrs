use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, IntoSystem, Query, ResMut, System};
use bevy_ecs::world::World;
use bytes::Bytes;
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_connection::BridgeTelemetry;
use mcrs_minecraft_engine_connection::InboundRateLimit;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_connection::{
    PRE_GAME_FRAMES_PER_TICK, PassMoment, TickWake, Woken, run_event_loop,
};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::{Instant, RawConnection, ReceivedPacket};
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::{ChatMode, DisplayedSkinParts, ParticleStatus};
use mcrs_minecraft_protocol::common::Brand;
use mcrs_minecraft_protocol::common::{KeepAlive, ServerboundPayload};
use mcrs_minecraft_protocol::configuration::KnownPack;
use mcrs_minecraft_protocol::configuration::{
    ServerboundClientInformation, ServerboundCustomPayload, ServerboundFinishConfiguration,
    ServerboundKeepAlive, ServerboundSelectKnownPacks,
};
use mcrs_minecraft_protocol::game;
use mcrs_minecraft_protocol::login::{ServerboundHello, ServerboundLoginAcknowledged};
use mcrs_minecraft_protocol::table::{Row, configuration_serverbound, login_serverbound};
use mcrs_minecraft_protocol::{Encode, Packet};
use std::sync::OnceLock;
use tokio::sync::mpsc;

fn spawn_connection(
    world: &mut World,
    state: ConnectionState,
) -> (Entity, mpsc::Sender<ReceivedPacket>) {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    let runtime = RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap()
    });
    let (raw, _outgoing, inbound) =
        runtime.block_on(async { RawConnection::new_for_test_full(16) });
    let entity = world
        .spawn((ServerSideConnection { raw: Box::new(raw) }, state))
        .id();
    (entity, inbound)
}

fn frame_at<P: Encode + Packet>(packet: &P, timestamp: Instant) -> ReceivedPacket {
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();
    ReceivedPacket {
        timestamp,
        id: P::ID,
        payload: body.into(),
        verdict: None,
        sources: 1,
    }
}

fn frame<P: Encode + Packet>(packet: &P) -> ReceivedPacket {
    frame_at(packet, Instant::now())
}

fn keep_alive(payload: i64, timestamp: Instant) -> ReceivedPacket {
    frame_at(&ServerboundKeepAlive(KeepAlive { payload }), timestamp)
}

fn run(world: &mut World) {
    let mut system = IntoSystem::into_system(run_event_loop);
    system.initialize(world);
    let _ = system.run((), world);
    system.apply_deferred(world);
}

fn server_world() -> World {
    let mut world = World::new();
    world.insert_resource(PacketDispatcher::serverbound());
    world.init_resource::<BridgeTelemetry>();
    world
}

fn raw_frame(id: i32) -> ReceivedPacket {
    ReceivedPacket {
        timestamp: Instant::now(),
        id,
        payload: Bytes::new(),
        verdict: None,
        sources: 1,
    }
}

fn counted_faults(world: &World) -> Vec<String> {
    let counts = world.resource::<PacketDispatcher>();
    let mut faults = Vec::new();
    for (state, names) in [
        (ConnectionState::Login, login_serverbound::NAMES),
        (
            ConnectionState::Configuration,
            configuration_serverbound::NAMES,
        ),
    ] {
        let table = counts.counts_for(EndpointProfile::NATIVE, state).unwrap();
        for (row, name) in names.iter().enumerate() {
            if table.failures(row) > 0 {
                faults.push(format!("{state:?} {name}: {}", table.failures(row)));
            }
        }
        if table.unknown() > 0 {
            faults.push(format!("{state:?} unknown id: {}", table.unknown()));
        }
    }
    faults
}

#[derive(Resource, Default)]
struct KeepAlives(Vec<i64>);

fn record_keep_alives(event: On<Received<ServerboundKeepAlive>>, mut seen: ResMut<KeepAlives>) {
    if let Some(packet) = event.packet() {
        seen.0.push(packet.0.payload);
    }
}

#[test]
fn a_pass_reads_its_budget_and_leaves_the_rest_queued_in_order() {
    let mut world = server_world();
    world.init_resource::<KeepAlives>();
    world.add_observer(record_keep_alives);
    let (connection, tx) = spawn_connection(&mut world, ConnectionState::Configuration);
    let queued = 3 * PRE_GAME_FRAMES_PER_TICK as i64;
    let now = Instant::now();
    for payload in 0..queued {
        tx.try_send(keep_alive(payload, now)).unwrap();
    }

    for pass in 1..=3 {
        run(&mut world);
        let read = pass * PRE_GAME_FRAMES_PER_TICK as i64;
        assert_eq!(
            world.resource::<KeepAlives>().0,
            (0..read).collect::<Vec<_>>(),
            "pass {pass}"
        );
    }

    assert!(world.entity(connection).contains::<ServerSideConnection>());
    assert_eq!(
        world
            .resource::<BridgeTelemetry>()
            .disconnects
            .get(DisconnectCause::Flood),
        0
    );
    assert_eq!(counted_faults(&world), Vec::<String>::new());
}

#[test]
fn a_pass_between_ticks_serves_every_connection_without_a_tick() {
    let mut world = server_world();
    world.init_resource::<KeepAlives>();
    world.init_resource::<TickWake>();
    world.insert_resource(PassMoment::BetweenTicks);
    world.add_observer(record_keep_alives);
    let connections = 3 * PRE_GAME_FRAMES_PER_TICK as i64 + 1;
    let now = Instant::now();
    let senders: Vec<_> = (0..connections)
        .map(|payload| {
            let (_, tx) = spawn_connection(&mut world, ConnectionState::Configuration);
            tx.try_send(keep_alive(payload, now)).unwrap();
            tx
        })
        .collect();

    run(&mut world);
    assert_eq!(
        world.resource::<KeepAlives>().0.len(),
        PRE_GAME_FRAMES_PER_TICK,
        "a pass serves at most 16 connections"
    );

    let mut passes = 1;
    loop {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(30);
        if world.resource::<TickWake>().wait(deadline) != Some(Woken::PreGame) {
            break;
        }
        run(&mut world);
        passes += 1;
    }

    let mut served = world.resource::<KeepAlives>().0.clone();
    served.sort_unstable();
    assert_eq!(served, (0..connections).collect::<Vec<_>>());
    assert_eq!(passes, 4);
    drop(senders);
}

#[test]
fn a_connection_between_ticks_gets_its_budget_until_the_next_tick() {
    let mut world = server_world();
    world.init_resource::<KeepAlives>();
    world.insert_resource(PassMoment::BetweenTicks);
    world.add_observer(record_keep_alives);
    let (connection, tx) = spawn_connection(&mut world, ConnectionState::Configuration);
    let budget = PRE_GAME_FRAMES_PER_TICK as i64;
    let now = Instant::now();
    for payload in 0..3 * budget {
        tx.try_send(keep_alive(payload, now)).unwrap();
    }

    for _ in 0..3 {
        run(&mut world);
        assert_eq!(
            world.resource::<KeepAlives>().0,
            (0..budget).collect::<Vec<_>>()
        );
    }

    world.insert_resource(PassMoment::InTick);
    run(&mut world);
    assert_eq!(
        world.resource::<KeepAlives>().0,
        (0..2 * budget).collect::<Vec<_>>()
    );
    assert!(world.entity(connection).contains::<ServerSideConnection>());
}

#[test]
fn a_rate_above_the_limit_before_the_game_state_is_cut_off_like_one_in_it() {
    let mut world = server_world();
    world.insert_resource(InboundRateLimit(50));
    world.init_resource::<KeepAlives>();
    world.add_observer(record_keep_alives);
    let (connection, tx) = spawn_connection(&mut world, ConnectionState::Configuration);
    let start = Instant::now();

    for second in 0..4u32 {
        let arrival = start + std::time::Duration::from_secs(u64::from(second));
        for packet in 0..100 {
            let _ = tx.try_send(keep_alive(i64::from(second * 100 + packet), arrival));
        }
        for _ in 0..100 {
            run(&mut world);
        }
    }

    assert!(world.get_entity(connection).is_err());
    assert_eq!(
        world
            .resource::<BridgeTelemetry>()
            .disconnects
            .get(DisconnectCause::Flood),
        1
    );
    assert_eq!(
        world.resource::<KeepAlives>().0,
        (0..300).collect::<Vec<_>>(),
        "MVC-VAN-019: the first packet of the fourth second ends the connection"
    );
}

#[derive(Resource, Default)]
struct Dispatched(Vec<(ConnectionState, i32)>);

fn record<R: Row>(
    event: On<Received<R>>,
    states: Query<&ConnectionState>,
    mut dispatched: ResMut<Dispatched>,
) {
    let state = *states.get(event.entity).unwrap();
    dispatched
        .0
        .push((state, <R::Packet<'static> as Packet>::ID));
}

fn answer_like_the_server(world: &mut World) {
    world.add_observer(record::<ServerboundHello<'static>>);
    world.add_observer(record::<ServerboundLoginAcknowledged>);
    world.add_observer(record::<ServerboundCustomPayload<'static>>);
    world.add_observer(record::<ServerboundClientInformation<'static>>);
    world.add_observer(record::<ServerboundSelectKnownPacks<'static>>);
    world.add_observer(record::<ServerboundFinishConfiguration>);
    world.add_observer(record::<game::ServerboundKeepAlive>);
    world.add_observer(
        |event: On<Received<ServerboundLoginAcknowledged>>, mut commands: Commands| {
            commands
                .entity(event.entity)
                .insert(ConnectionState::Configuration);
        },
    );
    world.add_observer(
        |event: On<Received<ServerboundFinishConfiguration>>, mut commands: Commands| {
            commands.entity(event.entity).insert(ConnectionState::Game);
        },
    );
}

#[test]
fn a_login_and_configuration_sent_in_one_burst_reaches_the_game_state() {
    let mut world = server_world();
    world.init_resource::<Dispatched>();
    answer_like_the_server(&mut world);
    let (connection, tx) = spawn_connection(&mut world, ConnectionState::Login);

    let mut hello = vec![5];
    hello.extend_from_slice(b"Steve");
    hello.extend_from_slice(&[0; 16]);
    tx.try_send(ReceivedPacket {
        timestamp: Instant::now(),
        id: ServerboundHello::ID,
        payload: Bytes::from(hello),
        verdict: None,
        sources: 1,
    })
    .unwrap();
    tx.try_send(frame(&ServerboundLoginAcknowledged)).unwrap();
    tx.try_send(frame(&ServerboundCustomPayload::from(
        ServerboundPayload::Brand(Brand { brand: "vanilla" }),
    )))
    .unwrap();
    tx.try_send(frame(&ServerboundClientInformation(ClientInformation {
        locale: "en_us",
        view_distance: 12,
        chat_mode: ChatMode::Enabled,
        chat_colors: true,
        displayed_skin_parts: DisplayedSkinParts::from_bits(0x7f),
        main_arm: MainArm::Right,
        enable_text_filtering: false,
        allow_server_listings: true,
        particle_status: ParticleStatus::All,
    })))
    .unwrap();
    tx.try_send(frame(&ServerboundSelectKnownPacks {
        known_packs: vec![KnownPack {
            namespace: "minecraft",
            id: "core",
            version: "1",
        }],
    }))
    .unwrap();
    tx.try_send(frame(&ServerboundFinishConfiguration)).unwrap();
    let first_game_frame = game::ServerboundKeepAlive(KeepAlive { payload: 7 });
    tx.try_send(frame(&first_game_frame)).unwrap();

    run(&mut world);
    run(&mut world);
    run(&mut world);

    assert_eq!(
        world.resource::<Dispatched>().0,
        [
            (ConnectionState::Login, ServerboundHello::ID),
            (ConnectionState::Login, ServerboundLoginAcknowledged::ID),
            (ConnectionState::Configuration, ServerboundCustomPayload::ID),
            (
                ConnectionState::Configuration,
                ServerboundClientInformation::ID
            ),
            (
                ConnectionState::Configuration,
                ServerboundSelectKnownPacks::ID
            ),
            (
                ConnectionState::Configuration,
                ServerboundFinishConfiguration::ID
            ),
        ]
    );
    assert_eq!(
        world.get::<ConnectionState>(connection),
        Some(&ConnectionState::Game)
    );
    assert_eq!(
        world
            .resource::<BridgeTelemetry>()
            .disconnects
            .get(DisconnectCause::Flood),
        0
    );
    assert_eq!(counted_faults(&world), Vec::<String>::new());
    let mut connection = world.get_mut::<ServerSideConnection>(connection).unwrap();
    let queued = connection.raw.try_recv().unwrap().unwrap();
    assert_eq!(queued.id, game::ServerboundKeepAlive::ID);
}

#[test]
fn a_fault_behind_an_acknowledgement_nobody_accepts_is_counted_in_its_state() {
    let mut world = server_world();
    let (_connection, tx) = spawn_connection(&mut world, ConnectionState::Login);
    tx.try_send(frame(&ServerboundLoginAcknowledged)).unwrap();
    tx.try_send(raw_frame(login_serverbound::NAMES.len() as i32))
        .unwrap();

    run(&mut world);
    run(&mut world);

    assert_eq!(counted_faults(&world), ["Login unknown id: 1"]);
}

#[test]
fn unknown_id_before_game_state_is_counted_and_ends_connection() {
    let mut world = server_world();
    let (login, login_tx) = spawn_connection(&mut world, ConnectionState::Login);
    let (configuration, configuration_tx) =
        spawn_connection(&mut world, ConnectionState::Configuration);
    login_tx
        .try_send(raw_frame(login_serverbound::NAMES.len() as i32))
        .unwrap();
    configuration_tx
        .try_send(raw_frame(configuration_serverbound::NAMES.len() as i32 + 3))
        .unwrap();
    configuration_tx.try_send(raw_frame(-1)).unwrap();

    run(&mut world);

    assert_eq!(
        counted_faults(&world),
        ["Login unknown id: 1", "Configuration unknown id: 1"],
        "the frame behind the first fault is never read"
    );
    for connection in [login, configuration] {
        assert!(world.get_entity(connection).is_err());
    }
}
