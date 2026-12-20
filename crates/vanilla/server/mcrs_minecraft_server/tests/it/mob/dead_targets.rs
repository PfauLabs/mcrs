use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bridge::SessionConnection;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};
use mcrs_minecraft_text::{IntoText, TranslateArg};
use mcrs_minecraft_vanilla_access::AccessCommandsPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer};
use crate::mock_connection;
use crate::support::{chats, player_display_name};

const DEAD: Uuid = Uuid::from_u128(1);
const LIVE: Uuid = Uuid::from_u128(2);
const FAR: Uuid = Uuid::from_u128(3);

#[derive(Clone, Copy)]
enum Runner {
    Dead,
    Live,
}

enum After {
    Stays { dead_moves: bool, live_moves: bool },
    Kicked,
}

struct Case {
    line: &'static str,
    runner: Runner,
    reply: fn() -> Text<Named>,
    after: After,
}

struct Fixture {
    server: PlayServer,
    dead: Entity,
    live: Entity,
}

impl Fixture {
    fn start() -> Self {
        let mut app = host_app::make_host_app();
        app.add_plugins(CommandPlugin::<VanillaCommands>::new());
        app.add_plugins(VanillaCommandsPlugin);
        app.add_plugins(AccessCommandsPlugin);
        app.add_plugins((
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaRespawnPlugin::default(),
        ));
        let mut server = PlayServer::start_in(
            app,
            &[
                ("minecraft:overworld", "minecraft:overworld"),
                ("minecraft:the_nether", "minecraft:the_nether"),
            ],
            &[(DEAD, 3), (LIVE, 3), (FAR, 3)],
            0,
        );
        load_stone_column(&mut server);
        let nether = host_app::label_of(&server.app, "minecraft:the_nether");
        let (dead, _) = server.join(DEAD, "Dead");
        let (live, _) = server.join(LIVE, "Live");
        let (far, _) = server.join_in(nether, FAR, "Far");
        let _ = server.ticks_all(5);
        let mut world = Self { server, dead, live };
        world.run(live, "tp @s ~5 ~ ~");
        world.run(dead, "kill @s");
        world.run(far, "kill @s");
        let _ = world.server.ticks_all(2);
        let dead_player = world.server.player(dead);
        let far_player = world.server.player_in(nether, far).unwrap();
        for (dim, player) in [(world.server.dim, dead_player), (nether, far_player)] {
            assert!(
                !host_app::health_view(world.server.world_in(dim), player)
                    .unwrap()
                    .health
                    .has_health(),
                "the kill leaves the player dead"
            );
        }
        world
    }

    fn run(&mut self, anchor: Entity, line: &str) -> Vec<Text<Named>> {
        chats(&self.server.send(
            anchor,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        ))
    }

    fn position(&mut self, anchor: Entity) -> Transform {
        let player = self.server.player(anchor);
        *self.server.world().get::<Transform>(player).unwrap()
    }
}

fn not_found(key: &'static str) -> Text<Named> {
    crate::command::commands::red(Text::translate(key, vec![]))
}

const CASES: [Case; 14] = [
    Case {
        line: "tp @p ~ ~10 ~",
        runner: Runner::Dead,
        reply: || {
            Text::translate(
                "commands.teleport.success.location.single",
                vec![
                    player_display_name("Live", LIVE),
                    "8.500000".into_text(),
                    "74.000000".into_text(),
                    "8.500000".into_text(),
                ],
            )
        },
        after: After::Stays {
            dead_moves: false,
            live_moves: true,
        },
    },
    Case {
        line: "tp Dead ~ ~10 ~",
        runner: Runner::Live,
        reply: || not_found("argument.entity.notfound.entity"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "tp Live Dead",
        runner: Runner::Live,
        reply: || {
            Text::translate(
                "commands.teleport.success.entity.single",
                vec![
                    player_display_name("Live", LIVE),
                    player_display_name("Dead", DEAD),
                ],
            )
        },
        after: After::Stays {
            dead_moves: false,
            live_moves: true,
        },
    },
    Case {
        line: "gamemode adventure Dead",
        runner: Runner::Live,
        reply: || not_found("argument.entity.notfound.player"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "gamemode adventure @s",
        runner: Runner::Dead,
        reply: || not_found("argument.entity.notfound.player"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "gamemode adventure",
        runner: Runner::Dead,
        reply: || not_found("argument.entity.notfound.player"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "tp ~ ~10 ~",
        runner: Runner::Dead,
        reply: || not_found("argument.entity.notfound.entity"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "gamemode creative Far",
        runner: Runner::Live,
        reply: || not_found("argument.entity.notfound.player"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "kill @e[type=player]",
        runner: Runner::Live,
        reply: || {
            Text::translate(
                "commands.kill.success.single",
                vec![player_display_name("Live", LIVE)],
            )
        },
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "kill Dead",
        runner: Runner::Live,
        reply: || {
            Text::translate(
                "commands.kill.success.single",
                vec![player_display_name("Dead", DEAD)],
            )
        },
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "damage Dead 1",
        runner: Runner::Live,
        reply: || not_found("argument.entity.notfound.entity"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "attribute Dead minecraft:max_health base set 10",
        runner: Runner::Live,
        reply: || not_found("argument.entity.notfound.entity"),
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "attribute Dead minecraft:max_health get",
        runner: Runner::Live,
        reply: || {
            Text::translate_args(
                "commands.attribute.value.get.success",
                vec![
                    TranslateArg::Text(Text::translate("attribute.name.max_health", vec![])),
                    TranslateArg::Text(player_display_name("Dead", DEAD)),
                    TranslateArg::Number(NbtTag::Double(20.0)),
                ],
            )
        },
        after: After::Stays {
            dead_moves: false,
            live_moves: false,
        },
    },
    Case {
        line: "kick Dead",
        runner: Runner::Live,
        reply: || {
            Text::translate(
                "commands.kick.success",
                vec![
                    player_display_name("Dead", DEAD),
                    Text::translate("multiplayer.disconnect.kicked", vec![]),
                ],
            )
        },
        after: After::Kicked,
    },
];

#[test]
fn a_blocked_command_selects_no_dead_player_and_the_others_still_do() {
    for case in CASES {
        let mut world = Fixture::start();
        let dead_before = world.position(world.dead);
        let live_before = world.position(world.live);
        let mode_before = world.server.game_mode(world.dead);
        let runner = match case.runner {
            Runner::Dead => world.dead,
            Runner::Live => world.live,
        };
        let connection = world
            .server
            .app
            .world()
            .get::<SessionConnection>(world.dead)
            .unwrap()
            .entity();
        let (raw, _outgoing) = mock_connection::make_mock_raw_connection();
        world
            .server
            .app
            .world_mut()
            .entity_mut(connection)
            .insert(ServerSideConnection { raw: Box::new(raw) });
        let replies = world.run(runner, case.line);
        assert_eq!(replies.first(), Some(&(case.reply)()), "{}", case.line);
        let dead_disconnected = world
            .server
            .app
            .world()
            .get::<ServerSideConnection>(connection)
            .is_none();
        let After::Stays {
            dead_moves,
            live_moves,
        } = case.after
        else {
            assert!(dead_disconnected, "{}", case.line);
            let live_moved = world.position(world.live) != live_before;
            assert!(!live_moved, "{}", case.line);
            continue;
        };
        assert!(!dead_disconnected, "{}", case.line);
        let live_moved = world.position(world.live) != live_before;
        let dead_moved = world.position(world.dead) != dead_before;
        assert_eq!(
            (dead_moved, live_moved),
            (dead_moves, live_moves),
            "{}",
            case.line
        );
        assert_eq!(
            world.server.game_mode(world.dead),
            mode_before,
            "{}",
            case.line
        );
    }
}
