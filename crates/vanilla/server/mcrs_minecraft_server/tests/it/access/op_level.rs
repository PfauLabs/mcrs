use bevy_ecs::entity::Entity;
use mcrs_command::Limits;
use mcrs_minecraft_command_engine::{CommandLimits, CommandPlugin};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_host::OpListHostPlugin;
use mcrs_minecraft_engine_shared::{OPS_FILE, OpList, OpListEntry, PlayerOpLevel};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item::{ItemHoverMap, Text};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundGameEvent;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChangeGameMode;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_vanilla_access::AccessCommandsPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_wire::Bounded;

use crate::host_app::{self, PlayServer, sent_to};
use crate::support::{LevelStep, failed, game_mode_of, level_steps, named, op_statuses};

const ADMIN: Uuid = Uuid::from_u128(1);

fn start(ops: &[(Uuid, u8)], default_level: u8) -> PlayServer {
    PlayServer::start(host_app::make_host_app(), ops, default_level)
}

fn game_mode_changes(packets: &[PacketPayload]) -> Vec<GameMode> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::GameEvent(ClientboundGameEvent {
                game_event: GameEventKind::ChangeGameMode(mode),
            }) => Some(*mode),
            _ => None,
        })
        .collect()
}

fn other_mode(mode: GameMode) -> GameMode {
    if mode == GameMode::Survival {
        GameMode::Creative
    } else {
        GameMode::Survival
    }
}

#[test]
fn an_op_level_comes_from_the_list_or_the_default_and_every_change_reaches_the_client() {
    let listed = Uuid::new_v4();
    let mut server = start(&[(listed, 2)], 1);
    a_listed_op_receives_its_level_after_login_and_may_use_it(&mut server, listed);
    an_unlisted_player_receives_the_default_level_and_every_change_to_it(&mut server);
}

fn a_listed_op_receives_its_level_after_login_and_may_use_it(server: &mut PlayServer, uuid: Uuid) {
    let (anchor, packets, mode) = server.join_to(uuid, "op_level", game_mode_of);

    assert_eq!(op_statuses(&packets), vec![26]);
    let login = packets
        .iter()
        .position(|packet| matches!(packet, PacketPayload::PlayerLogin(_)))
        .expect("the player logs in");
    let status = packets
        .iter()
        .position(|packet| matches!(packet, PacketPayload::OpLevelEntityEvent(_)))
        .unwrap();
    assert!(
        login < status,
        "the client applies the status to the player the login packet creates"
    );

    let target = other_mode(mode);
    server.queue(anchor, &ServerboundChangeGameMode { mode: target });
    let (packets, mode) = server.ticks_to_player(anchor, 2, game_mode_of);
    assert_eq!(game_mode_changes(&packets), vec![target]);
    assert_eq!(mode, target);
}

fn an_unlisted_player_receives_the_default_level_and_every_change_to_it(server: &mut PlayServer) {
    let (anchor, packets) = server.join(Uuid::new_v4(), "unlisted");
    assert_eq!(op_statuses(&packets), vec![25]);
    assert!(op_statuses(&server.ticks(anchor, 2)).is_empty());

    server.on_player(anchor, |world, player| {
        world.get_mut::<PlayerOpLevel>(player).unwrap().0 = 3;
    });

    assert_eq!(op_statuses(&server.ticks(anchor, 2)), vec![27]);
}

fn start_with_commands() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.insert_resource(CommandLimits(Limits::default()));
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(AccessCommandsPlugin);
    app.add_plugins(OpListHostPlugin);
    PlayServer::start(app, &[(ADMIN, 3)], 0)
}

struct Answer {
    source: Vec<Text<Named>>,
    target: Vec<PacketPayload>,
}

fn run(server: &mut PlayServer, source: Entity, target: Entity, line: &str) -> Answer {
    server.queue(
        source,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    );
    let packets = server.ticks_all(3);
    let session = |anchor| server.session_of(anchor).unwrap();
    let source = sent_to(session(source), packets.clone())
        .into_iter()
        .filter_map(|packet| match packet {
            PacketPayload::SystemChat { content, .. } => {
                Some(content.clone().map(&ItemHoverMap).unwrap())
            }
            _ => None,
        })
        .collect();
    Answer {
        source,
        target: sent_to(session(target), packets),
    }
}

fn start_with_ops_file(automatic: Uuid) -> (PlayServer, std::path::PathBuf) {
    let mut server = start_with_commands();
    let dir = std::env::temp_dir().join(format!("mcrs-loopback-ops-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(OPS_FILE);
    let admin = OpListEntry {
        level: 3,
        ..OpListEntry::owner(ADMIN, "Admin".to_owned())
    };
    OpList::new([admin]).save(&path).unwrap();
    let mut ops = OpList::read(&path).unwrap();
    assert!(ops.grant_loopback(OpListEntry::owner(automatic, "Auto".to_owned())));
    server.app.insert_resource(ops);
    (server, path)
}

fn names_in(path: &std::path::Path) -> Vec<String> {
    OpList::read_entries(path)
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect()
}

#[test]
fn op_commands_change_levels_and_keep_the_automatic_operator_out_of_the_file() {
    let automatic = Uuid::new_v4();
    let (mut server, path) = start_with_ops_file(automatic);
    let (admin, _) = server.join(ADMIN, "Admin");
    let (auto, _) = server.join(automatic, "Auto");

    op_of_an_automatic_operator_fails_and_writes_nothing(&mut server, admin, auto, &path);
    a_write_of_the_ops_file_leaves_the_automatic_operator_out(&mut server, admin, &path);
    op_and_deop_change_online_level_at_once_and_fail_without_change(&mut server, admin);
    let ops = server.app.world().resource::<OpList>();
    assert_eq!(ops.get(&automatic).map(|entry| entry.level), Some(4));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

fn op_of_an_automatic_operator_fails_and_writes_nothing(
    server: &mut PlayServer,
    admin: Entity,
    auto: Entity,
    path: &std::path::Path,
) {
    let op = run(server, admin, auto, "op Auto");
    assert_eq!(op.source, [failed("commands.op.failed")]);
    assert_eq!(names_in(path), ["Admin"]);
}

fn a_write_of_the_ops_file_leaves_the_automatic_operator_out(
    server: &mut PlayServer,
    admin: Entity,
    path: &std::path::Path,
) {
    let (other, _) = server.join(Uuid::new_v4(), "Other");

    let op = run(server, admin, other, "op Other");
    assert_eq!(op.source, [named("commands.op.success", "Other")]);
    assert_eq!(names_in(path), ["Admin", "Other"]);
}

fn op_and_deop_change_online_level_at_once_and_fail_without_change(
    server: &mut PlayServer,
    admin: Entity,
) {
    let target_id = Uuid::new_v4();
    let (target, _) = server.join(target_id, "Target");

    let op = run(server, admin, target, "op target");
    assert_eq!(op.source, [named("commands.op.success", "Target")]);
    assert_eq!(
        level_steps(&op.target),
        [LevelStep::OpLevel(28), LevelStep::Commands]
    );
    let host_level = |server: &mut PlayServer| {
        let ops = server.app.world().resource::<OpList>();
        ops.get(&target_id).map(|entry| entry.level)
    };
    assert_eq!(host_level(server), Some(4));
    assert_eq!(
        run(server, admin, target, "op Target").source,
        [failed("commands.op.failed")]
    );

    let deop = run(server, admin, target, "deop Target");
    assert_eq!(deop.source, [named("commands.deop.success", "Target")]);
    assert_eq!(
        level_steps(&deop.target),
        [LevelStep::OpLevel(24), LevelStep::Commands]
    );
    assert_eq!(host_level(server), None);
    assert_eq!(
        run(server, admin, target, "deop Target").source,
        [failed("commands.deop.failed")]
    );
}
