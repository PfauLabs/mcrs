use bevy_ecs::entity::Entity;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_channel::{CommandHandoff, SourceState, ToDim};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_host::ServerStateHostPlugin;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::WorldHost;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundChangeDifficulty;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChangeDifficulty, ServerboundChatCommand,
    ServerboundClientCommand, ServerboundLockDifficulty,
};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::{
    VanillaChatPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
    VanillaRespawnPlugin,
};
use mcrs_minecraft_text::{Color, IntoText};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_server_state::{ServerStateCommandsPlugin, ServerStatePlugin};

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer, sent_to};
use crate::support::chats;

const OPERATOR: Uuid = Uuid::from_u128(1);
const GUEST: Uuid = Uuid::from_u128(2);
const VIEWER: Uuid = Uuid::from_u128(3);

fn start(host: Option<Uuid>) -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(ServerStateHostPlugin);
    app.add_plugins(ServerStatePlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(ServerStateCommandsPlugin);
    if let Some(host) = host {
        app.insert_resource(WorldHost(host));
    }
    PlayServer::start(app, &[(OPERATOR, 2)], 0)
}

fn change(difficulty: Difficulty, locked: bool) -> ClientboundChangeDifficulty {
    ClientboundChangeDifficulty { difficulty, locked }
}

fn changes(packets: &[PacketPayload]) -> Vec<ClientboundChangeDifficulty> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::ChangeDifficulty(change) => Some(*change),
            _ => None,
        })
        .collect()
}

fn request(server: &mut PlayServer, anchor: Entity, difficulty: Difficulty) -> Vec<PacketPayload> {
    server.send(
        anchor,
        &ServerboundChangeDifficulty {
            difficulty: VarInt(difficulty.id()),
        },
    )
}

fn lock(server: &mut PlayServer, anchor: Entity) {
    server.send(anchor, &ServerboundLockDifficulty { locked: true });
}

fn run(server: &mut PlayServer, anchor: Entity, line: &str) -> Vec<PacketPayload> {
    server.send(
        anchor,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    )
}

fn difficulty_text(key: &'static str, difficulty: Difficulty) -> Text<Named> {
    Text::translate(
        key,
        vec![Text::translate(
            difficulty.translation_key(),
            Vec::<Text<Named>>::new(),
        )],
    )
}

#[test]
fn a_request_and_a_lock_change_the_difficulty_only_for_a_gamemaster_or_the_host() {
    struct Case {
        name: &'static str,
        host: Option<Uuid>,
        sender: Uuid,
        allowed: bool,
    }
    let cases = [
        Case {
            name: "gamemaster",
            host: None,
            sender: OPERATOR,
            allowed: true,
        },
        Case {
            name: "guest",
            host: None,
            sender: GUEST,
            allowed: false,
        },
        Case {
            name: "guest that hosts the world",
            host: Some(GUEST),
            sender: GUEST,
            allowed: true,
        },
    ];
    for case in cases {
        let mut server = start(case.host);
        let (sender, _) = server.join(case.sender, "sender");
        let (viewer, _) = server.join(VIEWER, "viewer");
        let viewer = server.session_of(viewer).unwrap();
        let hard = Request::Change(ServerboundChangeDifficulty {
            difficulty: VarInt(Difficulty::Hard.id()),
        });
        let steps = [
            (hard, change(Difficulty::Hard, false)),
            (hard, change(Difficulty::Hard, false)),
            (
                Request::Lock(ServerboundLockDifficulty { locked: true }),
                change(Difficulty::Hard, true),
            ),
            (
                Request::Lock(ServerboundLockDifficulty { locked: false }),
                change(Difficulty::Hard, false),
            ),
        ];
        for (request, announced) in steps {
            match request {
                Request::Change(packet) => server.queue(sender, &packet),
                Request::Lock(packet) => server.queue(sender, &packet),
            }
            let seen = changes(&sent_to(viewer, server.ticks_all(2)));
            let expected = if case.allowed {
                vec![announced]
            } else {
                vec![]
            };
            assert_eq!(seen, expected, "{}: {announced:?}", case.name);
        }
    }
}

#[derive(Clone, Copy)]
enum Request {
    Change(ServerboundChangeDifficulty),
    Lock(ServerboundLockDifficulty),
}

#[test]
fn a_locked_difficulty_refuses_requests_and_the_command_still_sets_it() {
    let mut server = start(None);
    let (operator, _) = server.join(OPERATOR, "op");
    lock(&mut server, operator);

    assert_eq!(
        changes(&request(&mut server, operator, Difficulty::Hard)),
        []
    );

    let packets = run(&mut server, operator, "difficulty peaceful");
    let difficulty = packets
        .iter()
        .position(|packet| matches!(packet, PacketPayload::ChangeDifficulty(_)));
    let feedback = packets
        .iter()
        .position(|packet| matches!(packet, PacketPayload::SystemChat(_)));
    assert!(
        difficulty.is_some() && difficulty < feedback,
        "the change reaches the player before the feedback: {packets:?}"
    );
    assert_eq!(changes(&packets), [change(Difficulty::Peaceful, true)]);
    assert_eq!(
        chats(&packets),
        [difficulty_text(
            "commands.difficulty.success",
            Difficulty::Peaceful
        )]
    );

    let packets = run(&mut server, operator, "difficulty peaceful");
    assert_eq!(changes(&packets), []);
    assert_eq!(
        chats(&packets),
        [difficulty_text("commands.difficulty.failure", Difficulty::Peaceful).color(Color::RED)]
    );
    assert_eq!(
        chats(&run(&mut server, operator, "difficulty")),
        [difficulty_text(
            "commands.difficulty.query",
            Difficulty::Peaceful
        )]
    );
}

#[test]
fn a_console_run_reaches_each_operator_with_the_server_name() {
    let mut server = start(None);
    let (operator, _) = server.join(OPERATOR, "op");
    let (guest, _) = server.join(GUEST, "guest");
    let dim = server.dim;
    server.submit_to(
        dim,
        ToDim::Command(Box::new(CommandHandoff::single(
            dim,
            PlayerSession::SERVER,
            "difficulty hard".to_owned(),
            SourceState::server(dim),
            0,
        ))),
    );
    let packets = server.ticks_all(2);
    let to = |anchor: Entity| {
        let session = server
            .session_of(anchor)
            .expect("a joined player has a session");
        chats(&sent_to(session, packets.clone()))
    };

    assert_eq!(
        to(operator),
        [Text::translate(
            "chat.type.admin",
            vec![
                "Server".into_text(),
                difficulty_text("commands.difficulty.success", Difficulty::Hard),
            ],
        )
        .color(Color::GRAY)
        .italic()]
    );
    assert_eq!(to(guest), []);
}

#[test]
fn a_respawn_beside_a_change_in_another_dimension_ends_with_the_new_difficulty() {
    let mut app = host_app::make_host_app();
    app.add_plugins(ServerStateHostPlugin);
    app.add_plugins(ServerStatePlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(ServerStateCommandsPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin,
    ));
    let mut server = PlayServer::start_in(
        app,
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[(OPERATOR, 2), (GUEST, 2)],
        0,
    );
    load_stone_column(&mut server);
    let overworld = server.dim;
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    server
        .world_in(overworld)
        .resource_mut::<GameRules>()
        .set(GameRule::RespawnRadius, 0);
    let (dying, _) = server.join_in(overworld, GUEST, "dying");
    let (changer, _) = server.join_in(end, OPERATOR, "changer");
    let dying_session = server.session_of(dying).unwrap();
    run(&mut server, dying, "kill @s");
    let _ = server.ticks_all(2);

    server.queue(
        dying,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
    server.queue(
        changer,
        &ServerboundChangeDifficulty {
            difficulty: VarInt(Difficulty::Hard.id()),
        },
    );
    let sent = sent_to(dying_session, server.ticks_all(3));

    assert!(
        sent.iter()
            .any(|packet| matches!(packet, PacketPayload::Respawn(_))),
        "the dead player respawns in this run"
    );
    assert_eq!(
        changes(&sent).last(),
        Some(&change(Difficulty::Hard, false)),
        "DIFF-WIRE-002: the last difficulty the client sees is the current one"
    );
}
