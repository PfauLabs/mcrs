use crate::mock_connection;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageRegistry;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_bridge::{OutboundQueue, bridge_outbound};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player::despawn_inbound_player;
use mcrs_minecraft_engine_session::{DimPlayerIndex, Owner, PlayerSession, Session};
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;

use mock_connection::{
    build_bridge_world, drain_queue, register_session, run_system, spawn_connection, write_packet,
};

#[test]
fn cross_player_isolation() {
    let mut world = build_bridge_world();

    let session_a = PlayerSession(1);
    let socket_a = spawn_connection(&mut world);
    register_session(&mut world, session_a, socket_a);

    let anchor_a = world
        .query::<(Entity, &Session)>()
        .iter(&world)
        .find(|(_, session)| session.0 == session_a)
        .map(|(anchor, _)| anchor)
        .expect("session_a registered");
    world.despawn(anchor_a);

    let raw_index = socket_a.index();
    world.despawn(socket_a);

    let session_b = PlayerSession(2);
    let socket_b = spawn_connection(&mut world);
    register_session(&mut world, session_b, socket_b);

    write_packet(&mut world, PacketTarget::SinglePlayer(session_a), 1);
    run_system(&mut world, bridge_outbound);

    let queue_b = world
        .get::<OutboundQueue>(socket_b)
        .expect("OutboundQueue on socket_b");
    assert_eq!(
        queue_b.total_len(),
        0,
        "packet stamped with removed session_a must not reach session_b's queue"
    );

    write_packet(&mut world, PacketTarget::SinglePlayer(session_b), 2);
    run_system(&mut world, bridge_outbound);

    let packets_b = drain_queue(&mut world, socket_b);
    assert_eq!(packets_b.len(), 1, "session_b must receive its own packets");

    let _ = raw_index;
}

#[test]
fn stale_despawn_does_not_kill_fresh_player() {
    let mut world = World::new();
    MessageRegistry::register_message::<InboundPlayerDespawn>(&mut world);
    MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
    world.init_resource::<DimPlayerIndex>();

    let entity_b = world.spawn((Player, Owner(PlayerSession(2)))).id();

    world
        .resource_mut::<Messages<InboundPlayerDespawn>>()
        .write(InboundPlayerDespawn {
            session: PlayerSession(1),
        });

    run_system(&mut world, despawn_inbound_player);

    assert!(
        world.get_entity(entity_b).is_ok(),
        "entity_b must survive a stale despawn for a different session"
    );

    let index = world.resource::<DimPlayerIndex>();
    assert!(
        index.0.contains_key(&PlayerSession(2)),
        "DimPlayerIndex must still contain session_b after stale despawn"
    );
}
