use crate::host_app::{self, PlayServer};
use crate::mock_connection;

use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bridge::{OutboundQueue, dispatch_encode};
use mcrs_minecraft_engine_bus::{
    OutboundPlayerPacket, PacketPayload, PacketTarget, UnsignedPlayerChat,
};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_network::OutboundReceiver;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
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
