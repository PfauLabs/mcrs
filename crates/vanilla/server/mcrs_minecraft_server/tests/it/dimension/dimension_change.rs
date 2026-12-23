use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_math::DVec3;
use mcrs_engine_link::Placement;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_core::{Difficulty, DifficultyEdit, Look};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget, to};
use mcrs_minecraft_engine_channel::{edit_ops, edit_server};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_edge::{Answers, MuxerPlacement, deliver_answers};
use mcrs_minecraft_engine_entity::{
    ChangeDimensionRequest, DimensionChangeCause, Rotation, Transform,
};
use mcrs_minecraft_engine_host::{OpListHostPlugin, ServerStateHostPlugin};
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_server::take_dim_outputs;
use mcrs_minecraft_engine_session::{Place, SessionPlacement};
use mcrs_minecraft_engine_shared::{EditOps, GameProfile, PlayerFlying, PlayerOpLevel, ServerEdit};
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_environment::{AdvanceTime, WorldClock};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundChangeDifficulty, ClientboundChunkCacheRadius,
};
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundMovePlayerPos,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_replication_codec::LIST_INTERVAL_TICKS;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_chat::ChatPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::command::chat::line;
use crate::host_app::{self, PlayServer};
use crate::support::{
    LevelStep, changes, client_information, level_steps, op_statuses, row, rows_hold,
};

fn player_in(server: &mut PlayServer, dim: Entity, anchor: Entity) -> Option<(Entity, Transform)> {
    let player = server.player_in(dim, anchor)?;
    let transform = *server.world_in(dim).get::<Transform>(player)?;
    Some((player, transform))
}

fn epoch_of(server: &PlayServer, anchor: Entity) -> u32 {
    server
        .app
        .world()
        .get::<SessionPlacement>(anchor)
        .unwrap()
        .epoch()
}

fn position_of(packets: &[PacketPayload], wanted: impl Fn(&PacketPayload) -> bool) -> usize {
    packets
        .iter()
        .position(wanted)
        .unwrap_or_else(|| panic!("{packets:?}"))
}

fn the_end() -> ResourceKeyBuf<mcrs_minecraft_dimension_key::registry_keys::Dimension> {
    "minecraft:the_end".parse().unwrap()
}

fn request_the_end(server: &mut PlayServer, overworld: Entity, anchor: Entity) {
    let (player, transform) = player_in(server, overworld, anchor).unwrap();
    server
        .world_in(overworld)
        .resource_mut::<Messages<ChangeDimensionRequest>>()
        .write(ChangeDimensionRequest {
            player,
            to: the_end(),
            transform,
            cause: DimensionChangeCause::Travel,
        });
}

fn count(packets: &[PacketPayload], wanted: impl Fn(&PacketPayload) -> bool) -> usize {
    packets.iter().filter(|packet| wanted(packet)).count()
}

fn the_change_packets_carry_the_player(
    packets: &[PacketPayload],
    network_id: i32,
    transform: Transform,
) {
    let respawn = position_of(packets, |packet| {
        matches!(packet, PacketPayload::Respawn(_))
    });
    let PacketPayload::Respawn(sent) = &packets[respawn] else {
        unreachable!()
    };
    assert_eq!(
        sent.player_spawn_info.dimension.as_str(),
        "minecraft:the_end"
    );
    assert_eq!(
        sent.data_to_keep,
        KeptPlayerData::new()
            .with_attribute_modifiers(true)
            .with_entity_data(true)
    );
    let events: Vec<usize> = packets
        .iter()
        .enumerate()
        .filter(|(_, packet)| matches!(packet, PacketPayload::OpLevelEntityEvent(_)))
        .map(|(at, _)| at)
        .collect();
    let [event] = events[..] else {
        panic!("the arrival sends the level once: {packets:?}");
    };
    let PacketPayload::OpLevelEntityEvent(level) = &packets[event] else {
        unreachable!()
    };
    assert_eq!(
        level.entity_id, network_id,
        "the player keeps its network id"
    );
    let moved = position_of(packets, |packet| {
        matches!(packet, PacketPayload::PlayerPosition(_))
    });
    let PacketPayload::PlayerPosition(position) = &packets[moved] else {
        unreachable!()
    };
    assert_eq!(position.position, transform.translation);
    assert_eq!(position.look.yaw, 90.0);
    let loading = position_of(packets, |packet| {
        matches!(packet, PacketPayload::GameEvent(event)
            if matches!(event.game_event, GameEventKind::LevelChunksLoadStart))
    });
    assert!(
        respawn < event && event < moved && moved < loading,
        "respawn {respawn}, level {event}, position {moved}, chunk load start {loading}"
    );
}

fn the_level_packets_are_in_the_order_of_the_spec(
    joined: &[PacketPayload],
    changed: &[PacketPayload],
) {
    for (when, packets, locked, arrival, placement) in [
        (
            "join",
            joined,
            false,
            LevelStep::Login,
            [LevelStep::Position, LevelStep::Abilities],
        ),
        (
            "change",
            changed,
            true,
            LevelStep::Respawn { data_to_keep: 3 },
            [LevelStep::Abilities, LevelStep::Position],
        ),
    ] {
        let [first, second] = placement;
        assert_eq!(
            level_steps(packets),
            [
                arrival,
                LevelStep::OpLevel(PlayerOpLevel(0).entity_status()),
                LevelStep::Commands,
                first,
                second,
                LevelStep::Time,
                LevelStep::ChunkLoadStart,
                LevelStep::TickingState,
                LevelStep::FrozenTicks,
            ],
            "{when}"
        );
        let arrival = position_of(packets, |packet| {
            matches!(
                packet,
                PacketPayload::PlayerLogin(_) | PacketPayload::Respawn(_)
            )
        });
        assert_eq!(
            changes(&packets[arrival..]).last(),
            Some(&ClientboundChangeDifficulty {
                difficulty: Difficulty::Hard,
                locked,
            }),
            "{when}: DIFF-WIRE-002, a difficulty follows the arrival with the current values"
        );
    }
}

fn the_game_mode_is_told_once(joined: &[PacketPayload], changed: &[PacketPayload], mode: GameMode) {
    let login_mode = joined.iter().find_map(|packet| match packet {
        PacketPayload::PlayerLogin(login) => Some(login.player_spawn_info.game_mode),
        _ => None,
    });
    let respawn_mode = changed.iter().find_map(|packet| match packet {
        PacketPayload::Respawn(respawn) => Some(respawn.player_spawn_info.game_mode),
        _ => None,
    });
    assert_eq!(login_mode, Some(mode));
    assert_eq!(respawn_mode, Some(mode));

    let is_abilities = |packet: &PacketPayload| matches!(packet, PacketPayload::PlayerAbilities(_));
    let is_list_entry =
        |packet: &PacketPayload| matches!(packet, PacketPayload::PlayerInfoUpdate { .. });
    let is_mode_event = |packet: &PacketPayload| {
        matches!(
            packet,
            PacketPayload::GameEvent(event)
                if matches!(event.game_event, GameEventKind::ChangeGameMode(_))
        )
    };
    for (when, packets, list_entries) in [("login", joined, 1), ("change", changed, 0)] {
        assert_eq!(count(packets, is_abilities), 1, "{when}: {packets:?}");
        assert_eq!(count(packets, is_list_entry), list_entries, "{when}");
        assert_eq!(count(packets, is_mode_event), 0, "{when}");
    }
}

fn the_chunk_cache_view_is_told_once(joined: &[PacketPayload], changed: &[PacketPayload]) {
    let is_center =
        |packet: &PacketPayload| matches!(packet, PacketPayload::SetChunkCacheCenter(_));
    let is_radius =
        |packet: &PacketPayload| matches!(packet, PacketPayload::SetChunkCacheRadius(_));
    let is_login = |packet: &PacketPayload| matches!(packet, PacketPayload::PlayerLogin(_));
    let is_respawn = |packet: &PacketPayload| matches!(packet, PacketPayload::Respawn(_));
    for (when, packets, entered) in [
        ("login", joined, position_of(joined, is_login)),
        ("change", changed, position_of(changed, is_respawn)),
    ] {
        assert_eq!(count(packets, is_center), 1, "{when}: {packets:?}");
        assert_eq!(count(packets, is_radius), 1, "{when}: {packets:?}");
        let center = position_of(packets, is_center);
        let radius = position_of(packets, is_radius);
        assert!(
            entered < center && entered < radius,
            "{when}: the client takes the view after it entered the level: {packets:?}"
        );
        if let Some(batch) = packets
            .iter()
            .position(|packet| matches!(packet, PacketPayload::ChunkBatchStart(_)))
        {
            assert!(center < batch && radius < batch, "{when}: {packets:?}");
        }
    }
    let told: Vec<i32> = joined
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerLogin(login) => Some(login.chunk_radius.0),
            PacketPayload::SetChunkCacheRadius(radius) => Some(radius.radius.0),
            _ => None,
        })
        .collect();
    assert_eq!(
        told,
        [2, 2],
        "the login and the cache radius tell the view distance"
    );
}

fn every_clock_is_sent_after_the_abilities(
    joined: &[PacketPayload],
    changed: &[PacketPayload],
    registered: usize,
) {
    let is_abilities = |packet: &PacketPayload| matches!(packet, PacketPayload::PlayerAbilities(_));
    let is_time = |packet: &PacketPayload| matches!(packet, PacketPayload::SetTime(_));
    let is_loading = |packet: &PacketPayload| {
        matches!(packet, PacketPayload::GameEvent(event)
            if matches!(event.game_event, GameEventKind::LevelChunksLoadStart))
    };
    for (when, packets) in [("login", joined), ("change", changed)] {
        assert_eq!(count(packets, is_time), 1, "{when}: {packets:?}");
        let sent = packets
            .iter()
            .find_map(|packet| match packet {
                PacketPayload::SetTime(time) => Some(time.clocks.len()),
                _ => None,
            })
            .unwrap();
        assert_eq!(sent, registered, "{when}: every registered clock is sent");
        let abilities = position_of(packets, is_abilities);
        let time = position_of(packets, is_time);
        let loading = position_of(packets, is_loading);
        assert!(
            abilities < time && time < loading,
            "{when}: abilities {abilities}, time {time}, chunk load start {loading}"
        );
    }
}

fn a_clock_that_does_not_advance_has_rate_zero(
    joined: &[PacketPayload],
    changed: &[PacketPayload],
) {
    for (when, packets) in [("login", joined), ("change", changed)] {
        let rates: Vec<f32> = packets
            .iter()
            .filter_map(|packet| match packet {
                PacketPayload::SetTime(time) => Some(time.clocks.iter().map(|clock| clock.rate)),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!rates.is_empty(), "{when}: {packets:?}");
        assert!(
            rates.iter().all(|&rate| rate == 0.0),
            "{when}: CMD-TIME-009, {rates:?}"
        );
    }
}

#[test]
fn a_join_and_a_dimension_change_send_their_packets_as_the_client_needs_them() {
    let mut app = host_app::make_host_app();
    app.insert_resource(TickPace::new(20));
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(ServerStateHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(WorldClockPlugin);
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let edit = |server: &mut PlayServer, edit| {
        server.app.world_mut().trigger(ServerEdit::Difficulty(edit));
        server.ticks_all(1);
    };
    edit(&mut server, DifficultyEdit::Set(Difficulty::Hard));
    let (anchor, joined) = server.join(Uuid::new_v4(), "Walker");
    edit(&mut server, DifficultyEdit::Lock);
    let overworld = server.dim;
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let network_id = joined
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::PlayerLogin(login) => Some(login.player_id),
            _ => None,
        })
        .unwrap();
    let (player, _) = player_in(&mut server, overworld, anchor).unwrap();
    let mode = server
        .world_in(overworld)
        .get::<PlayerGameMode>(player)
        .unwrap()
        .0;
    assert_ne!(mode, GameMode::default(), "a mode other than the default");
    let transform = Transform {
        translation: DVec3::new(100.5, 49.0, 0.5),
        rotation: Rotation::new(90.0, 0.0),
    };
    server
        .world()
        .resource_mut::<Messages<ChangeDimensionRequest>>()
        .write(ChangeDimensionRequest {
            player,
            to: the_end(),
            transform,
            cause: DimensionChangeCause::Travel,
        });

    let mut changed = server.ticks(anchor, 1);
    assert!(player_in(&mut server, overworld, anchor).is_none());
    assert!(
        player_in(&mut server, end, anchor).is_none(),
        "the player arrives on the next tick of the new dimension"
    );
    changed.extend(server.ticks(anchor, 1));
    let (arrived, at) = player_in(&mut server, end, anchor).unwrap();
    assert_eq!(at, transform);
    assert_eq!(
        server
            .world_in(end)
            .get::<GameProfile>(arrived)
            .map(|profile| profile.username.as_str()),
        Some("Walker"),
        "the player takes its registered components"
    );
    changed.extend(server.ticks(anchor, 1));
    let registered = server
        .app
        .world()
        .resource::<CurrentRegistries>()
        .registry::<WorldClock>()
        .unwrap()
        .len();
    assert!(registered > 0);

    let mut failed = Vec::new();
    row(&mut failed, "the change carries the player", || {
        the_change_packets_carry_the_player(&changed, network_id, transform);
    });
    row(&mut failed, "the order of the level packets", || {
        the_level_packets_are_in_the_order_of_the_spec(&joined, &changed);
    });
    row(&mut failed, "the game mode", || {
        the_game_mode_is_told_once(&joined, &changed, mode);
    });
    row(&mut failed, "the chunk cache view", || {
        the_chunk_cache_view_is_told_once(&joined, &changed);
    });
    row(&mut failed, "the clocks", || {
        every_clock_is_sent_after_the_abilities(&joined, &changed, registered);
    });
    row(&mut failed, "a clock that does not advance", || {
        a_clock_that_does_not_advance_has_rate_zero(&joined, &changed);
    });
    rows_hold(failed);
}

#[test]
fn the_dimension_left_reaches_the_mover_before_its_respawn_under_the_old_epoch() {
    for muxer in [Placement::Inline, Placement::Thread] {
        muxer_bytes_precede_the_respawn(muxer);
    }
}

fn muxer_bytes_precede_the_respawn(muxer: Placement) {
    let mut app = host_app::make_host_app();
    app.insert_resource(MuxerPlacement(muxer));
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let (mover, _) = server.join(Uuid::new_v4(), "Mover");
    let (watched, _) = server.join(Uuid::new_v4(), "Watched");
    let overworld = server.dim;
    let session = server.session_of(mover).unwrap();
    let (player, transform) = player_in(&mut server, overworld, mover).unwrap();
    let (walker, walked) = player_in(&mut server, overworld, watched).unwrap();
    let epoch = epoch_of(&server, mover);
    let world = server.world();
    world.get_mut::<Transform>(walker).unwrap().translation = walked.translation + DVec3::X;
    world
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .write(to(
            session,
            PacketPayload::SetChunkCacheRadius(ClientboundChunkCacheRadius { radius: VarInt(31) }),
        ));
    world
        .resource_mut::<Messages<ChangeDimensionRequest>>()
        .write(ChangeDimensionRequest {
            player,
            to: the_end(),
            transform,
            cause: DimensionChangeCause::Travel,
        });

    server.app.update();
    take_dim_outputs(server.app.world_mut());
    deliver_answers(server.app.world_mut(), Answers::All);

    let mut sent: Vec<OutboundPlayerPacket> = server
        .app
        .world_mut()
        .resource_mut::<Messages<OutboundPlayerPacket>>()
        .drain()
        .collect();
    let held = sent
        .iter()
        .position(|packet| {
            matches!(
                &packet.data,
                PacketPayload::SetChunkCacheRadius(radius) if radius.radius.0 == 31
            )
        })
        .unwrap_or_else(|| panic!("{muxer:?}: the held packet left with the change: {sent:?}"));
    assert_eq!(sent[held].epoch, Some(epoch), "{muxer:?}");
    let arrived = epoch_of(&server, mover);
    assert_ne!(arrived, epoch, "{muxer:?}");

    sent.extend(server.ticks_all(2));
    let respawned = sent
        .iter()
        .position(|packet| matches!(packet.data, PacketPayload::Respawn(_)))
        .unwrap();
    assert!(held < respawned, "{muxer:?}");
    let to_mover = |packet: &&OutboundPlayerPacket| matches!(packet.target, PacketTarget::SinglePlayer(target) if target == session);
    let epochs: Vec<Option<u32>> = sent[respawned..]
        .iter()
        .filter(to_mover)
        .map(|packet| packet.epoch)
        .collect();
    assert!(
        !epochs.is_empty() && epochs.iter().all(|&at| at == Some(arrived)),
        "{muxer:?}: the respawn and every later packet carry the new epoch {arrived}: {epochs:?}"
    );
    let packets = host_app::sent_to(session, sent);
    let respawn = position_of(&packets, |packet| {
        matches!(packet, PacketPayload::Respawn(_))
    });
    let replicated: Vec<usize> = packets
        .iter()
        .enumerate()
        .filter(|(_, packet)| matches!(packet, PacketPayload::Replication(_)))
        .map(|(at, _)| at)
        .collect();
    assert!(
        !replicated.is_empty() && replicated.iter().all(|&at| at < respawn),
        "{muxer:?}: the move of the watched player in the tick the mover left comes before the respawn {respawn}: {replicated:?}"
    );

    let later = server.ticks(mover, 2 * LIST_INTERVAL_TICKS as usize);
    let records: Vec<i32> = host_app::replicated(&later)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        records,
        Vec::<i32>::new(),
        "{muxer:?}: the Overworld owes the mover nothing after its respawn"
    );
}

#[test]
fn a_mover_takes_what_another_dimension_edits_in_the_tick_it_leaves() {
    let walker = Uuid::from_u128(9);
    let mut app = host_app::make_host_app();
    app.add_plugins((OpListHostPlugin, ServerStateHostPlugin));
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[(walker, 4)],
        0,
    );
    let (anchor, joined) = server.join(walker, "Walker");
    let overworld = server.dim;
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let last_difficulty =
        |packets: &[PacketPayload]| changes(packets).last().map(|change| change.difficulty);
    assert_ne!(last_difficulty(&joined), Some(Difficulty::Hard));

    request_the_end(&mut server, overworld, anchor);
    edit_ops(server.world_in(nether), EditOps::Remove(walker));
    edit_server(
        server.world_in(nether),
        ServerEdit::Difficulty(DifficultyEdit::Set(Difficulty::Hard)),
    );
    let changed = server.ticks(anchor, 3);
    let (arrived, _) = player_in(&mut server, end, anchor).unwrap();

    let mut failed = Vec::new();
    row(&mut failed, "the grant of the host", || {
        assert_eq!(op_statuses(&changed), [PlayerOpLevel(0).entity_status()]);
        assert_eq!(
            server.world_in(end).get::<PlayerOpLevel>(arrived),
            Some(&PlayerOpLevel(0))
        );
    });
    row(&mut failed, "the difficulty", || {
        position_of(&changed, |packet| {
            matches!(packet, PacketPayload::Respawn(_))
        });
        assert_eq!(
            last_difficulty(&changed),
            Some(Difficulty::Hard),
            "DIFF-WIRE-002: {changed:?}"
        );
    });
    rows_hold(failed);
}

fn the_observers_see_the_mover_with_its_network_id(
    server: &PlayServer,
    packets: &[OutboundPlayerPacket],
    (walker, network_id): (Uuid, i32),
    (anchor, greeter, greeter_uuid): (Entity, Entity, Uuid),
) {
    let greeter = server.session_of(greeter).unwrap();
    let entered: Vec<VarInt> =
        host_app::decoded::<ClientboundAddEntity>(&host_app::sent_to(greeter, packets.to_vec()))
            .into_iter()
            .filter(|add| add.uuid == walker)
            .map(|add| add.id)
            .collect();
    assert_eq!(
        entered,
        [VarInt(network_id)],
        "the walker keeps its network id"
    );
    let mover = server.session_of(anchor).unwrap();
    assert!(
        host_app::decoded::<ClientboundAddEntity>(&host_app::sent_to(mover, packets.to_vec()))
            .iter()
            .any(|add| add.uuid == greeter_uuid),
        "the walker subscribes to the tiles of the new dimension and sees the greeter"
    );
    assert!(
        !packets
            .iter()
            .any(|packet| matches!(packet.data, PacketPayload::PlayerInfoUpdate { .. })),
        "the own entry of the walker is not sent again"
    );
}

fn a_move_after_the_change_is_applied(
    server: &mut PlayServer,
    end: Entity,
    anchor: Entity,
    arrival: &[PacketPayload],
) {
    server.load(anchor);
    let teleport = arrival
        .iter()
        .rev()
        .find_map(|packet| match packet {
            PacketPayload::PlayerPosition(position) => Some(position),
            _ => None,
        })
        .unwrap();
    server.send(
        anchor,
        &ServerboundAcceptTeleportation {
            teleport_id: teleport.teleport_id,
            position: teleport.position.into(),
            look: Look::default(),
        },
    );

    let to = teleport.position + DVec3::X;
    server.send(
        anchor,
        &ServerboundMovePlayerPos {
            position: to.into(),
            flags: MoveFlags::new().with_on_ground(true),
        },
    );

    let (_, at) = player_in(server, end, anchor).unwrap();
    assert_eq!(at.translation, to);
}

fn the_hidden_chat_holds(server: &mut PlayServer, anchor: Entity) {
    server.queue(anchor, &line("hello"));
    let sent = server.ticks_all(2);

    let session = server.session_of(anchor).unwrap();
    let told: Vec<String> = sent
        .iter()
        .filter(|packet| matches!(packet.target, PacketTarget::SinglePlayer(target) if target == session))
        .filter_map(|packet| match &packet.data {
            PacketPayload::SystemChat(chat) => match &chat.content.to_text().unwrap().content {
                TextContent::Translate { translate, .. } => Some(translate.to_string()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(told, ["chat.disabled.options"]);
    assert!(
        !sent
            .iter()
            .any(|packet| matches!(packet.target, PacketTarget::AllPlayers)),
        "a hidden chat broadcasts nothing"
    );
}

fn a_change_a_player_cannot_complete_leaves_it_where_it_is(
    server: &mut PlayServer,
    overworld: Entity,
    end: Entity,
) {
    let (unplaced, _) = server.join(Uuid::new_v4(), "Disconnected");
    let (stripped, _) = server.join(Uuid::new_v4(), "Stripped");
    let (_, stood) = player_in(server, overworld, unplaced).unwrap();
    let (player, stands) = player_in(server, overworld, stripped).unwrap();
    server
        .world_in(overworld)
        .entity_mut(player)
        .remove::<PlayerFlying>();
    request_the_end(server, overworld, stripped);
    request_the_end(server, overworld, unplaced);
    server
        .app
        .world_mut()
        .get_mut::<SessionPlacement>(unplaced)
        .unwrap()
        .set(Place::Unplaced);

    let sent = server.ticks_all(2);

    for (case, anchor, transform) in [
        ("disconnected", unplaced, stood),
        ("without its arrival state", stripped, stands),
    ] {
        assert!(player_in(server, end, anchor).is_none(), "{case}");
        assert_eq!(
            player_in(server, overworld, anchor).map(|(_, at)| at),
            Some(transform),
            "{case}"
        );
        let session = server.session_of(anchor).unwrap();
        let sent = host_app::sent_to(session, sent.clone());
        assert!(
            !sent.iter().any(|packet| matches!(
                packet,
                PacketPayload::Respawn(_) | PacketPayload::PlayerPosition(_)
            )),
            "{case}: {sent:?}"
        );
    }
}

#[test]
fn a_player_keeps_its_state_across_a_dimension_change() {
    let mut app = host_app::make_host_app();
    app.add_dimension_plugin(ChatPlugin);
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let (anchor, joined) = server.join(Uuid::new_v4(), "Walker");
    let overworld = server.dim;
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let walker = server.app.world().get::<GameProfile>(anchor).unwrap().id;
    let network_id = joined
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::PlayerLogin(login) => Some(login.player_id),
            _ => None,
        })
        .unwrap();
    let greeter_uuid = Uuid::new_v4();
    let (greeter, _) = server.join_in(end, greeter_uuid, "Greeter");
    server.queue(anchor, &client_information(2, ChatMode::Hidden));
    server.ticks_all(2);
    request_the_end(&mut server, overworld, anchor);
    let packets = server.ticks_all(3);
    let mover = server.session_of(anchor).unwrap();
    let arrival = host_app::sent_to(mover, packets.clone());

    let mut failed = Vec::new();
    row(&mut failed, "the observers", || {
        the_observers_see_the_mover_with_its_network_id(
            &server,
            &packets,
            (walker, network_id),
            (anchor, greeter, greeter_uuid),
        );
    });
    row(&mut failed, "a move", || {
        a_move_after_the_change_is_applied(&mut server, end, anchor, &arrival);
    });
    row(&mut failed, "the chat mode", || {
        the_hidden_chat_holds(&mut server, anchor);
    });
    row(&mut failed, "a change that cannot complete", || {
        a_change_a_player_cannot_complete_leaves_it_where_it_is(&mut server, overworld, end);
    });
    rows_hold(failed);
}
