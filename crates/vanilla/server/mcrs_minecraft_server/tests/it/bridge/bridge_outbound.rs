use crate::mock_connection;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_bridge::{OutboundQueue, QueuedPacket, bridge_outbound};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::{ConnectionState, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_resource_id::Id;
use smallvec::SmallVec;

use mcrs_minecraft_engine_session::{Place, PlayerSession, SessionPlacement};
use mock_connection::{
    build_bridge_world, drain_queue, marker_seq, register_player, register_player_at,
    register_session, run_system, spawn_connection, write_packet, write_packet_broadcast,
};

#[test]
fn a_packet_target_reaches_exactly_its_players() {
    #[derive(Debug)]
    enum Target {
        First,
        FirstDim,
        All,
        FirstLastAndAbsent,
    }

    for (target, expected) in [
        (Target::First, [1, 0, 0]),
        (Target::FirstDim, [1, 1, 0]),
        (Target::All, [1, 1, 1]),
        (Target::FirstLastAndAbsent, [1, 0, 1]),
    ] {
        let mut world = build_bridge_world();
        let dim_a = Entity::from_raw_u32(100).expect("nonzero");
        let dim_b = Entity::from_raw_u32(101).expect("nonzero");
        let sockets: Vec<Entity> = (0..3).map(|_| spawn_connection(&mut world)).collect();
        let players: Vec<(Entity, PlayerSession)> = sockets
            .iter()
            .zip([dim_a, dim_a, dim_b])
            .map(|(&socket, dim)| register_player(&mut world, socket, dim))
            .collect();

        let packet_target = match target {
            Target::First => PacketTarget::SinglePlayer(players[0].1),
            Target::FirstDim => PacketTarget::AllInDim(dim_a),
            Target::All => PacketTarget::AllPlayers,
            Target::FirstLastAndAbsent => {
                let absent = PlayerSession(999);
                let set: SmallVec<[PlayerSession; 8]> =
                    SmallVec::from_slice(&[players[0].1, players[2].1, absent]);
                PacketTarget::PlayerSet(set)
            }
        };
        write_packet_broadcast(&mut world, packet_target, 1);
        run_system(&mut world, bridge_outbound);

        let delivered: Vec<usize> = sockets
            .iter()
            .map(|&socket| world.get::<OutboundQueue>(socket).unwrap().total_len())
            .collect();
        assert_eq!(delivered, expected, "{target:?}");
    }
}

#[test]
fn packet_target_missing_queue_counted() {
    let mut world = build_bridge_world();

    let dim = Entity::from_raw_u32(400).expect("nonzero");

    let socket_no_queue = world.spawn_empty().id();
    let (_, session) = register_player(&mut world, socket_no_queue, dim);

    let before = world
        .resource::<mcrs_minecraft_engine_connection::BridgeTelemetry>()
        .outbound_undelivered_total;

    write_packet(&mut world, PacketTarget::SinglePlayer(session), Some(0), 0);

    run_system(&mut world, bridge_outbound);

    let after = world
        .resource::<mcrs_minecraft_engine_connection::BridgeTelemetry>()
        .outbound_undelivered_total;

    assert_eq!(
        after - before,
        1,
        "missing OutboundQueue should increment outbound_undelivered_total"
    );
}

#[test]
fn the_queue_drains_in_the_order_of_the_writes() {
    let mut world = build_bridge_world();

    let dim = Entity::from_raw_u32(500).expect("nonzero");
    let socket = spawn_connection(&mut world);
    let (_, session) = register_player(&mut world, socket, dim);

    for seq in [3, 2, 1] {
        write_packet(
            &mut world,
            PacketTarget::SinglePlayer(session),
            Some(0),
            seq,
        );
    }

    run_system(&mut world, bridge_outbound);

    let seqs: Vec<u32> = drain_queue(&mut world, socket)
        .iter()
        .map(|p| match p {
            QueuedPacket::Payload(payload) => marker_seq(payload).unwrap(),
            _ => panic!("expected a payload"),
        })
        .collect();

    assert_eq!(seqs, vec![3, 2, 1]);
}

#[test]
fn a_shared_packet_changes_the_prediction_as_for_one_player() {
    use mcrs_minecraft_core::BlockStateNumber;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundBlockEvent, ClientboundBlockUpdate,
    };
    use mcrs_voxel::BlockPos;

    let pos = BlockPos::new(1, 64, 0);
    for (data, changes_prediction) in [
        (
            PacketPayload::BlockUpdate(ClientboundBlockUpdate {
                block_pos: pos,
                block_state_id: BlockStateNumber(1),
            }),
            true,
        ),
        (
            PacketPayload::BlockEvent(ClientboundBlockEvent {
                pos,
                action: 0,
                param: 0,
                block: VarInt(1),
            }),
            false,
        ),
    ] {
        let mut world = build_bridge_world();
        let dim = Entity::from_raw_u32(500).expect("nonzero");
        let sockets = [spawn_connection(&mut world), spawn_connection(&mut world)];
        let lone = spawn_connection(&mut world);
        let lone_dim = Entity::from_raw_u32(501).expect("nonzero");
        for socket in sockets {
            register_player(&mut world, socket, dim);
        }
        let (_, lone_session) = register_player(&mut world, lone, lone_dim);
        for (target, epoch) in [
            (PacketTarget::AllInDim(dim), None),
            (PacketTarget::SinglePlayer(lone_session), Some(0)),
        ] {
            world.write_message(OutboundPlayerPacket {
                target,
                data: data.clone(),
                epoch,
            });
        }

        run_system(&mut world, bridge_outbound);

        let predicted: Vec<bool> = [sockets[0], sockets[1], lone]
            .into_iter()
            .flat_map(|socket| drain_queue(&mut world, socket))
            .map(|queued| queued.changes_prediction())
            .collect();
        assert_eq!(predicted, [changes_prediction; 3], "{data:?}");
    }
}

#[test]
fn broadcast_delivered_to_post_transfer_session() {
    let mut world = build_bridge_world();

    let dim = Entity::from_raw_u32(9998).expect("nonzero");
    let session = PlayerSession(1);
    let socket = spawn_connection(&mut world);
    register_session(&mut world, session, socket, 2);

    write_packet_broadcast(&mut world, PacketTarget::AllInDim(dim), 1);
    write_packet_broadcast(&mut world, PacketTarget::AllPlayers, 2);
    run_system(&mut world, bridge_outbound);
    assert_eq!(
        world.get::<OutboundQueue>(socket).unwrap().total_len(),
        2,
        "AllInDim + AllPlayers broadcasts must both reach a session at epoch 2 (broadcasts are not epoch-filtered)"
    );
}

#[test]
fn a_broadcast_skips_a_connection_outside_play() {
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(9997).expect("nonzero");
    let playing = spawn_connection(&mut world);
    let configuring = spawn_connection(&mut world);
    world
        .entity_mut(configuring)
        .insert(ConnectionState::Configuration);
    register_player(&mut world, playing, dim);
    register_player(&mut world, configuring, dim);

    write_packet_broadcast(&mut world, PacketTarget::AllPlayers, 1);
    run_system(&mut world, bridge_outbound);

    let delivered = [playing, configuring]
        .map(|socket| world.get::<OutboundQueue>(socket).unwrap().total_len());
    assert_eq!(delivered, [1, 0]);
}

#[test]
fn a_broadcast_reaches_only_attached_sessions() {
    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(9996).expect("nonzero");
    let players = [Place::Unplaced, Place::Joining(dim), Place::InDim(dim)].map(|place| {
        let socket = spawn_connection(&mut world);
        let (_, session) = register_player_at(&mut world, socket, place);
        (socket, session)
    });

    for target in [
        PacketTarget::AllPlayers,
        PacketTarget::AllInDim(dim),
        PacketTarget::PlayerSet(players.iter().map(|&(_, session)| session).collect()),
    ] {
        write_packet_broadcast(&mut world, target, 1);
    }
    run_system(&mut world, bridge_outbound);

    let delivered =
        players.map(|(socket, _)| world.get::<OutboundQueue>(socket).unwrap().total_len());
    assert_eq!(delivered, [0, 0, 3]);
}

#[test]
fn a_joining_session_takes_broadcasts_from_its_login_on() {
    #[derive(Debug, PartialEq)]
    enum Received {
        Login(ClientboundLogin),
        Marker(u32),
    }

    let mut world = build_bridge_world();
    let dim = Entity::from_raw_u32(9995).expect("nonzero");
    let socket = spawn_connection(&mut world);
    let (anchor, session) = register_player_at(&mut world, socket, Place::Joining(dim));
    let login = ClientboundLogin {
        player_id: 1,
        hardcore: false,
        dimensions: vec![OVERWORLD.into()],
        max_players: VarInt(20),
        chunk_radius: VarInt(8),
        simulation_distance: VarInt(8),
        reduced_debug_info: false,
        show_death_screen: true,
        do_limited_crafting: false,
        player_spawn_info: PlayerSpawnInfo::new(
            Id::checked(0, 1).unwrap(),
            OVERWORLD.into(),
            GameMode::Survival,
        ),
        online_mode: false,
        enforces_secure_chat: false,
    };

    write_packet_broadcast(&mut world, PacketTarget::AllPlayers, 1);
    world.write_message(OutboundPlayerPacket {
        target: PacketTarget::SinglePlayer(session),
        data: PacketPayload::PlayerLogin(login.clone()),
        epoch: Some(0),
    });
    for (target, seq) in [
        (PacketTarget::AllPlayers, 2),
        (PacketTarget::AllInDim(dim), 3),
        (PacketTarget::PlayerSet(SmallVec::from_slice(&[session])), 4),
    ] {
        write_packet_broadcast(&mut world, target, seq);
    }
    run_system(&mut world, bridge_outbound);

    let received: Vec<Received> = drain_queue(&mut world, socket)
        .into_iter()
        .map(|queued| match queued {
            QueuedPacket::Payload(PacketPayload::PlayerLogin(login)) => Received::Login(login),
            QueuedPacket::Payload(payload) => Received::Marker(marker_seq(&payload).unwrap()),
            other => panic!("one recipient takes the payload itself: {other:?}"),
        })
        .collect();
    assert_eq!(
        received,
        [
            Received::Login(login),
            Received::Marker(2),
            Received::Marker(3),
            Received::Marker(4),
        ]
    );
    assert_eq!(
        world.get::<SessionPlacement>(anchor).unwrap().place(),
        Place::InDim(dim)
    );
}
