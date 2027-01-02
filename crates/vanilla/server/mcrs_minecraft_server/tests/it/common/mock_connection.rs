use mcrs_minecraft_protocol::ConnectionState;
use std::borrow::Cow;
use std::sync::LazyLock;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageRegistry;
use bevy_ecs::system::{IntoSystem, System};
use bevy_ecs::world::World;
use mcrs_minecraft_connection_fixtures::{PlayedConnection, SentBatches};
use mcrs_minecraft_engine_bridge::{HostAnchorRef, OutboundQueue, QueuedPacket, SessionBundle};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::{Place, PlayerSession, PlayerSessionCounter, SessionPlacement};
use mcrs_minecraft_network::{FrameBuffers, Inbound, InboundSender, RawConnection};
use mcrs_minecraft_protocol::configuration::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::frame::PacketFrame;
use mcrs_minecraft_protocol::game::ClientboundDisconnect;
use mcrs_minecraft_protocol::login::GameProfile;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{EndpointProfile, Packet};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEvent;
use mcrs_minecraft_protocol_translation::Transform;
use mcrs_minecraft_text::{Text, TextContent};
use mcrs_minecraft_wire::{Bounded, Decode, VarInt};
use mcrs_voxel::BlockPos;
use tokio::runtime::Runtime;

pub type Outgoing = SentBatches<Transform>;

pub fn build_bridge_world() -> World {
    let mut world = World::new();
    MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
    world.init_resource::<mcrs_minecraft_engine_connection::BridgeTelemetry>();
    world.init_resource::<mcrs_minecraft_engine_bridge::PendingConnections>();
    world.init_resource::<mcrs_minecraft_engine_bridge::BridgeFrames>();
    world.init_resource::<mcrs_minecraft_engine_connection::TickWake>();
    world.init_resource::<mcrs_minecraft_engine_session::SessionAnchors>();
    world
}

pub fn spawn_connection(world: &mut World) -> Entity {
    world
        .spawn((OutboundQueue::default(), ConnectionState::Game))
        .id()
}

pub fn spawn_mock_connection(world: &mut World) -> (Entity, Outgoing) {
    let (raw, rx) = make_mock_raw_connection();
    let entity = world
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            OutboundQueue::default(),
        ))
        .id();
    (entity, rx)
}

pub fn play_disconnect_reason(frames: &[PacketFrame]) -> Text {
    let [frame] = frames else {
        panic!("{frames:?}");
    };
    assert_eq!(frame.id, ClientboundDisconnect::ID);
    ClientboundDisconnect::decode(&mut &frame.body[..])
        .unwrap()
        .reason
        .to_text()
        .unwrap()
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
    let session = world.resource_mut::<PlayerSessionCounter>().next(|_| false);
    let anchor = world
        .spawn(SessionBundle::placed(session, placed_at(place)))
        .id();
    world.entity_mut(socket).insert(HostAnchorRef(anchor));
    (anchor, session)
}

pub fn write_packet(world: &mut World, target: PacketTarget, seq: u32) {
    world.write_message(OutboundPlayerPacket {
        target,
        data: marker(seq),
    });
}

pub fn register_session(world: &mut World, session: PlayerSession, socket: Entity) {
    let dim = Entity::from_raw_u32(9998).expect("nonzero");
    let anchor = world
        .spawn(SessionBundle::placed(session, placed_at(Place::InDim(dim))))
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

pub fn make_mock_raw_connection() -> (RawConnection<Transform>, Outgoing) {
    make_mock_raw_connection_of(EndpointProfile::NATIVE)
}

pub fn make_mock_raw_connection_of(
    profile: &'static EndpointProfile,
) -> (RawConnection<Transform>, Outgoing) {
    let PlayedConnection {
        raw,
        sent,
        inbound: inbound_tx,
    } = PlayedConnection::new(Inbound::FromClient, profile).unwrap();
    TEST_RT.spawn(async move {
        let _keep = inbound_tx;
        std::future::pending::<()>().await;
    });
    (raw, sent)
}

pub fn bring_client_to(
    state: ConnectionState,
    raw: &mut RawConnection<Transform>,
    outgoing: &mut Outgoing,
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
    outgoing.for_each(drop);
}

pub fn make_mock_raw_connection_full() -> (RawConnection<Transform>, Outgoing, InboundSender) {
    let played = PlayedConnection::new(Inbound::FromClient, EndpointProfile::NATIVE).unwrap();
    (played.raw, played.sent, played.inbound)
}

pub fn disconnect_key(outgoing: &mut Outgoing) -> Option<String> {
    outgoing
        .frames()
        .unwrap()
        .iter()
        .filter(|frame| frame.id == ClientboundDisconnect::ID)
        .map(|frame| {
            let reason = ClientboundDisconnect::decode(&mut &frame.body[..])
                .unwrap()
                .reason
                .to_text()
                .unwrap();
            match &reason.content {
                TextContent::Translate { translate, .. } => translate.to_string(),
                other => panic!("{other:?}"),
            }
        })
        .last()
}

pub fn placed_at(place: Place) -> SessionPlacement {
    let mut placement = SessionPlacement::default();
    placement.set(place);
    placement
}
