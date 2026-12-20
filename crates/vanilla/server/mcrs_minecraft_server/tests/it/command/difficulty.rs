use bevy_app::App;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_channel::{CommandHandoff, SourceState, ToDim};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_host::ServerStateHostPlugin;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{Weather, WorldHost};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundChangeDifficulty;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ClientCommandAction, ServerboundChangeDifficulty, ServerboundClientCommand,
    ServerboundLockDifficulty,
};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::{
    VanillaChatPlugin, VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin,
};
use mcrs_minecraft_text::{Color, IntoText};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_minecraft_vanilla_server_state::{
    ServerStateCommandsPlugin, ServerStatePlugin, VanillaDifficultyRequestsPlugin,
};

use crate::command::commands::{command, load_stone_column};
use crate::host_app::{self, PlayServer, sent_to};
use crate::support::{changes, chats};

const OPERATOR: Uuid = Uuid::from_u128(1);
const GUEST: Uuid = Uuid::from_u128(2);
const VIEWER: Uuid = Uuid::from_u128(3);

fn command_app() -> App {
    let mut app = host_app::make_host_app();
    app.add_plugins((ServerStatePlugin, VanillaDifficultyRequestsPlugin));
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(ServerStateCommandsPlugin);
    app
}

fn start(host: Option<Uuid>) -> PlayServer {
    let mut app = command_app();
    app.add_plugins(ServerStateHostPlugin);
    if let Some(host) = host {
        app.insert_resource(WorldHost {
            id: host,
            name: "Host".to_owned(),
        });
    }
    PlayServer::start(app, &[(OPERATOR, 2)], 0)
}

fn change(difficulty: Difficulty, locked: bool) -> ClientboundChangeDifficulty {
    ClientboundChangeDifficulty { difficulty, locked }
}

fn request(server: &mut PlayServer, anchor: Entity, difficulty: Difficulty) {
    server.queue(
        anchor,
        &ServerboundChangeDifficulty {
            difficulty: VarInt(difficulty.id()),
        },
    );
}

fn lock(server: &mut PlayServer, anchor: Entity, locked: bool) {
    server.queue(anchor, &ServerboundLockDifficulty { locked });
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
        let (viewer, joined) = server.join(VIEWER, "viewer");
        let viewer = server.session_of(viewer).unwrap();
        let joined = changes(&joined).last().copied();
        let mut held = joined;
        let hard: fn(&mut PlayServer, Entity) = |server, anchor| {
            request(server, anchor, Difficulty::Hard);
        };
        let steps: [(fn(&mut PlayServer, Entity), _); 4] = [
            (hard, change(Difficulty::Hard, false)),
            (hard, change(Difficulty::Hard, false)),
            (
                |server, anchor| lock(server, anchor, true),
                change(Difficulty::Hard, true),
            ),
            (
                |server, anchor| lock(server, anchor, false),
                change(Difficulty::Hard, false),
            ),
        ];
        for (send, announced) in steps {
            send(&mut server, sender);
            if let Some(&last) = changes(&sent_to(viewer, server.ticks_all(2))).last() {
                held = Some(last);
            }
            let expected = if case.allowed {
                Some(announced)
            } else {
                joined
            };
            assert_eq!(held, expected, "{}: {announced:?}", case.name);
        }
    }
}

#[test]
fn a_locked_difficulty_refuses_requests_and_the_command_still_sets_it() {
    let mut server = start(None);
    let (operator, _) = server.join(OPERATOR, "op");
    lock(&mut server, operator, true);
    let _ = server.ticks(operator, 2);

    request(&mut server, operator, Difficulty::Hard);
    let packets = server.ticks(operator, 2);
    assert!(
        changes(&packets)
            .last()
            .is_none_or(|last| *last == change(Difficulty::Normal, true)),
        "{packets:?}"
    );

    let packets = command(&mut server, operator, "difficulty peaceful");
    assert_eq!(
        changes(&packets).last(),
        Some(&change(Difficulty::Peaceful, true))
    );
    assert_eq!(
        chats(&packets),
        [difficulty_text(
            "commands.difficulty.success",
            Difficulty::Peaceful
        )]
    );

    let packets = command(&mut server, operator, "difficulty peaceful");
    assert!(
        changes(&packets)
            .last()
            .is_none_or(|last| *last == change(Difficulty::Peaceful, true)),
        "{packets:?}"
    );
    assert_eq!(
        chats(&packets),
        [difficulty_text("commands.difficulty.failure", Difficulty::Peaceful).color(Color::RED)]
    );
    assert_eq!(
        chats(&command(&mut server, operator, "difficulty")),
        [difficulty_text(
            "commands.difficulty.query",
            Difficulty::Peaceful
        )]
    );
}

fn console(server: &mut PlayServer, dim: Entity, line: &str) {
    server.submit_to(
        dim,
        ToDim::Command(Box::new(CommandHandoff::single(
            dim,
            PlayerSession::SERVER,
            line.to_owned(),
            SourceState::server(dim),
            0,
        ))),
    );
}

#[test]
fn a_console_run_reaches_each_operator_with_the_server_name() {
    let mut server = start(None);
    let (operator, _) = server.join(OPERATOR, "op");
    let (guest, _) = server.join(GUEST, "guest");
    let dim = server.dim;
    console(&mut server, dim, "difficulty hard");
    console(&mut server, dim, "difficulty hard");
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
    let mut app = command_app();
    app.add_plugins(ServerStateHostPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaEntityAttributesPlugin,
        VanillaRespawnPlugin::default(),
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
    command(&mut server, dying, "kill @s");
    let _ = server.ticks_all(2);

    server.queue(
        dying,
        &ServerboundClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
    );
    request(&mut server, changer, Difficulty::Hard);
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

#[test]
fn two_runs_in_one_tick_announce_one_change() {
    for (name, second) in [
        ("the same dimension", "minecraft:overworld"),
        ("another dimension", "minecraft:the_end"),
    ] {
        let mut app = command_app();
        app.add_plugins(ServerStateHostPlugin);
        let mut server = PlayServer::start_in(
            app,
            &[
                ("minecraft:overworld", "minecraft:overworld"),
                ("minecraft:the_end", "minecraft:the_end"),
            ],
            &[(OPERATOR, 2)],
            0,
        );
        let overworld = server.dim;
        let second = host_app::label_of(&server.app, second);
        let (viewer, _) = server.join_in(overworld, VIEWER, "viewer");
        let viewer = server.session_of(viewer).unwrap();
        console(&mut server, overworld, "difficulty hard");
        console(&mut server, second, "difficulty hard");

        assert_eq!(
            changes(&sent_to(viewer, server.ticks_all(2))),
            [change(Difficulty::Hard, false)],
            "{name}"
        );
    }
}

#[test]
fn the_command_fails_without_a_host_difficulty() {
    let mut app = command_app();
    app.init_resource::<Weather>();
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    let (operator, _) = server.join(OPERATOR, "op");

    for line in ["difficulty", "difficulty hard"] {
        let packets = command(&mut server, operator, line);
        assert_eq!(changes(&packets), [], "{line}");
        assert!(
            !chats(&packets).iter().any(|text| [
                difficulty_text("commands.difficulty.query", Difficulty::Normal),
                difficulty_text("commands.difficulty.success", Difficulty::Hard),
            ]
            .contains(text)),
            "{line}: {packets:?}"
        );
    }
}
