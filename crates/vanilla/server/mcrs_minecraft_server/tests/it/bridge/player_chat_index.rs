use crate::host_app::{self, PlayServer};
use crate::mock_connection;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageRegistry;
use bevy_ecs::system::{IntoSystem, System};
use bevy_ecs::world::World;
use bytes::BytesMut;
use mcrs_minecraft_engine_bridge::{OutboundQueue, dispatch_encode};
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketPayload, PacketTarget, UnsignedPlayerChat,
};
use mcrs_minecraft_engine_connection::{BridgeTelemetry, ServerSideConnection};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{CompressionThreshold, Decode, Packet, PacketDecoder, VarInt};
use mcrs_minecraft_protocol_clientbound::chat::ChatTypeId;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerChat;
use mcrs_minecraft_text::{ItemHover, RawText, Text};

fn chat() -> PacketPayload {
    PacketPayload::PlayerChat(UnsignedPlayerChat {
        sender: Uuid::from_u128(1),
        content: "hi".to_owned(),
        timestamp: 0,
        unsigned_content: None,
        chat_type: ChatTypeId(0),
        sender_name: RawText::from_text(&Text::<ItemHover>::text("A")).unwrap(),
        target_name: None,
    })
}

fn login() -> PacketPayload {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    let (_, packets) = server.join(Uuid::from_u128(1), "A");
    packets
        .into_iter()
        .find(|packet| matches!(packet, PacketPayload::PlayerLogin(_)))
        .expect("a join sends login")
}

fn connection(world: &mut World) -> (Entity, OutboundReceiver) {
    let (raw, rx) = mock_connection::make_mock_raw_connection();
    let entity = world
        .spawn((
            ServerSideConnection { raw: Box::new(raw) },
            OutboundQueue::default(),
        ))
        .id();
    (entity, rx)
}

fn push(world: &mut World, entity: Entity, payload: PacketPayload) {
    world
        .get_mut::<OutboundQueue>(entity)
        .unwrap()
        .push(OutboundPlayerPacket {
            target: PacketTarget::AllPlayers,
            data: payload,
            session: PlayerSession(0),
            epoch: 0,
        });
}

fn indexes(rx: &mut OutboundReceiver) -> Vec<i32> {
    let mut decoder = PacketDecoder::new();
    while let Ok(blob) = rx.try_recv() {
        decoder.queue_bytes(BytesMut::from(&blob[..]));
    }
    let mut found = Vec::new();
    while let Some(frame) = decoder
        .try_next_packet(CompressionThreshold::default())
        .unwrap()
    {
        if frame.id == ClientboundPlayerChat::ID {
            found.push(VarInt::decode(&mut &frame.body[..]).unwrap().0);
        }
    }
    found
}

#[test]
fn chat_chain_index_counts_each_connection_from_zero_and_restarts_on_login() {
    let mut world = World::new();
    MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
    world.init_resource::<BridgeTelemetry>();
    world.init_resource::<mcrs_minecraft_engine_bridge::PendingConnections>();
    let (a, mut a_rx) = connection(&mut world);
    let (b, mut b_rx) = connection(&mut world);
    let mut dispatch = IntoSystem::into_system(dispatch_encode);
    dispatch.initialize(&mut world);
    let mut run = |world: &mut World| {
        let _ = dispatch.run((), world);
        dispatch.apply_deferred(world);
    };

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
