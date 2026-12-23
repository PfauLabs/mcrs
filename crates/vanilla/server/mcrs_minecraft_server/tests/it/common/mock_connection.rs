use mcrs_minecraft_protocol::ConnectionState;
use std::borrow::Cow;
use std::sync::LazyLock;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageRegistry;
use bevy_ecs::message::Messages;
use bevy_ecs::system::{IntoSystem, System};
use bevy_ecs::world::World;
use bytes::BytesMut;
use mcrs_minecraft_engine_bridge::{HostAnchorRef, OutboundQueue, QueuedPacket, SessionBundle};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{Place, PlayerSession, PlayerSessionCounter, SessionPlacement};
use mcrs_minecraft_network::RawConnection;
use mcrs_minecraft_network::{FrameBuffers, OutboundReceiver};
use mcrs_minecraft_protocol::configuration::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{
    Bounded, CompressionThreshold, Decode, Packet, PacketDecoder, VarInt,
};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEvent;
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::{Text, TextContent};
use mcrs_voxel::BlockPos;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

pub fn build_bridge_world() -> World {
    let mut world = World::new();
    MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
    world.init_resource::<mcrs_minecraft_engine_connection::BridgeTelemetry>();
    world.init_resource::<mcrs_minecraft_engine_bridge::PendingConnections>();
    world.init_resource::<mcrs_minecraft_engine_bridge::BridgeFrames>();
    world.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    world
}

pub fn spawn_connection(world: &mut World) -> Entity {
    world
        .spawn((OutboundQueue::default(), ConnectionState::Game))
        .id()
}

pub fn spawn_mock_connection(world: &mut World) -> (Entity, OutboundReceiver) {
    let (raw, rx) = make_mock_raw_connection();
    let entity = world
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            OutboundQueue::default(),
        ))
        .id();
    (entity, rx)
}

pub fn received_frames(outgoing: &mut OutboundReceiver) -> Vec<PacketFrame> {
    let mut decoder = PacketDecoder::new();
    while let Ok(blob) = outgoing.try_recv() {
        decoder.queue_bytes(BytesMut::from(&blob[..]));
    }
    std::iter::from_fn(|| {
        decoder
            .try_next_packet(CompressionThreshold::default())
            .unwrap()
    })
    .collect()
}

pub fn play_disconnect_reason(frames: &[PacketFrame]) -> Text {
    let [frame] = frames else {
        panic!("{frames:?}");
    };
    assert_eq!(frame.id, ClientboundDisconnect::ID);
    ClientboundDisconnect::decode(&mut &frame.body[..])
        .unwrap()
        .reason
}

pub fn register_player(world: &mut World, socket: Entity, dim: Entity) -> (Entity, PlayerSession) {
    register_player_at(world, socket, Place::InDim(dim))
}

pub fn register_player_at(
    world: &mut World,
    socket: Entity,
    place: Place,
) -> (Entity, PlayerSession) {
    if !world.contains_resource::<PlayerSessionCounter>() {
        world.init_resource::<PlayerSessionCounter>();
    }
    let session = world.resource_mut::<PlayerSessionCounter>().next();
    let anchor = world
        .spawn(SessionBundle::placed(
            session,
            SessionPlacement::new(place, 0),
        ))
        .id();
    world.entity_mut(socket).insert(HostAnchorRef(anchor));
    (anchor, session)
}

pub fn write_packet(
    world: &mut World,
    target: PacketTarget,
    session: PlayerSession,
    epoch: u32,
    seq: u32,
) {
    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write(OutboundPlayerPacket {
            target,
            data: marker(seq),
            session,
            epoch,
        });
}

pub fn write_packet_broadcast(world: &mut World, target: PacketTarget, seq: u32) {
    write_packet(world, target, PlayerSession(0), 0, seq);
}

pub fn write_packet_stamped(world: &mut World, session: PlayerSession, epoch: u32, seq: u32) {
    write_packet(
        world,
        PacketTarget::SinglePlayer(session),
        session,
        epoch,
        seq,
    );
}

pub fn register_session(world: &mut World, session: PlayerSession, socket: Entity, epoch: u32) {
    let dim = Entity::from_raw_u32(9998).expect("nonzero");
    let anchor = world
        .spawn(SessionBundle::placed(
            session,
            SessionPlacement::new(Place::InDim(dim), epoch),
        ))
        .id();
    world.entity_mut(socket).insert(HostAnchorRef(anchor));
}

pub fn run_system<S, Marker>(world: &mut World, system: S)
where
    S: IntoSystem<(), (), Marker>,
{
    let mut sys = IntoSystem::into_system(system);
    sys.initialize(world);
    let _ = sys.run((), world);
    sys.apply_deferred(world);
}

pub fn drain_queue(world: &mut World, socket: Entity) -> Vec<QueuedPacket> {
    let mut q = world
        .get_mut::<OutboundQueue>(socket)
        .expect("OutboundQueue present");
    std::mem::take(&mut *q).iter().cloned().collect()
}

pub fn marker(seq: u32) -> PacketPayload {
    PacketPayload::BlockEvent(ClientboundBlockEvent {
        pos: BlockPos::new(0, 0, 0),
        action: 0,
        param: 0,
        block: VarInt(seq as i32),
    })
}

pub fn marker_seq(payload: &PacketPayload) -> Option<u32> {
    match payload {
        PacketPayload::BlockEvent(packet) => Some(packet.block.0 as u32),
        _ => None,
    }
}

static TEST_RT: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("test tokio runtime")
});

pub fn make_mock_raw_connection() -> (RawConnection<Transform>, OutboundReceiver) {
    let (raw, outgoing_rx, inbound_tx) = make_mock_raw_connection_full();
    TEST_RT.spawn(async move {
        let _keep = inbound_tx;
        std::future::pending::<()>().await;
    });
    (raw, outgoing_rx)
}

pub fn bring_client_to(
    state: ConnectionState,
    raw: &mut RawConnection<Transform>,
    outgoing: &mut OutboundReceiver,
) {
    if matches!(
        state,
        ConnectionState::Configuration | ConnectionState::Game
    ) {
        let profile = GameProfile {
            id: Uuid::nil(),
            username: Bounded("Steve"),
            properties: Cow::default(),
        };
        raw.finish_login(profile, Uuid::nil());
        raw.login_acknowledged();
    }
    if state == ConnectionState::Game {
        raw.append(
            &ClientboundFinishConfiguration,
            &mut FrameBuffers::default(),
        )
        .unwrap();
    }
    raw.flush().unwrap();
    while outgoing.try_recv().is_ok() {}
}

pub fn make_mock_raw_connection_full() -> (
    RawConnection<Transform>,
    OutboundReceiver,
    mpsc::Sender<mcrs_minecraft_network::ReceivedPacket>,
) {
    TEST_RT.block_on(async { RawConnection::new_for_test_full(16) })
}

pub fn disconnect_key(outgoing: &mut OutboundReceiver) -> Option<String> {
    received_frames(outgoing)
        .iter()
        .filter(|frame| frame.id == ClientboundDisconnect::ID)
        .map(|frame| {
            let reason = ClientboundDisconnect::decode(&mut &frame.body[..])
                .unwrap()
                .reason;
            match &reason.content {
                TextContent::Translate { translate, .. } => translate.to_string(),
                other => panic!("{other:?}"),
            }
        })
        .last()
}
