use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_connection::ServerSideConnection;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};
use mcrs_minecraft_text::TranslateArg;
use mcrs_minecraft_vanilla_access::AccessCommandsPlugin;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_respawn::VanillaRespawnPlugin;
use mcrs_minecraft_wire::Bounded;

use crate::command::commands::{moved_to, queue_stone_column};
use crate::host_app::{self, PlayServer, player_of};
use crate::support::{chats, game_mode_of, player_display_name};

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
        queue_stone_column(&server, 0, 0);
        let nether = host_app::label_of(&server.app, "minecraft:the_nether");
        let (dead, _) = server.join(DEAD, "Dead");
        let (live, _) = server.join(LIVE, "Live");
        let (far, _) = server.join_in(nether, FAR, "Far");
        let _ = server.ticks_all(5);
        let mut world = Self { server, dead, live };
        world.run(live, "tp @s ~5 ~ ~");
        world.run(dead, "kill @s");
        world.run(far, "kill @s");
        let _ = world.server.ticks_all(1);
        let dead_session = world.server.session_of(dead).unwrap();
        let far_session = world.server.session_of(far).unwrap();
        let far_health = world
            .server
            .at_tick_end_in(nether, move |world| health_of(world, far_session));
        let (_, dead_health) = world
            .server
            .ticks_all_to(1, move |world| health_of(world, dead_session));
        let far_health = far_health.take().expect("the nether ran its tick");
        for health in [dead_health, far_health] {
            assert!(!health, "the kill leaves the player dead");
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

    fn seen(&self) -> impl FnOnce(&mut World) -> Seen + Send + 'static {
        let [dead, live] = [self.dead, self.live].map(|anchor| self.server.session_of(anchor));
        move |world| {
            let dead = dead.and_then(|session| player_of(world, session));
            let live = live.and_then(|session| player_of(world, session));
            Seen {
                dead: dead.and_then(|player| world.get::<Transform>(player).copied()),
                live: live.and_then(|player| world.get::<Transform>(player).copied()),
                dead_mode: dead.map(|player| game_mode_of(world, player)),
            }
        }
    }
}

struct Seen {
    dead: Option<Transform>,
    live: Option<Transform>,
    dead_mode: Option<GameMode>,
}

fn health_of(world: &mut World, session: PlayerSession) -> bool {
    let player = player_of(world, session).expect("the player is in the dimension");
    host_app::health_view(world, player)
        .unwrap()
        .health
        .has_health()
}

fn not_found(key: &'static str) -> Text<Named> {
    crate::command::commands::red(Text::translate(key, vec![]))
}

const CASES: [Case; 14] = [
    Case {
        line: "tp @p ~ ~10 ~",
        runner: Runner::Dead,
        reply: || {
            moved_to(
                player_display_name("Live", LIVE),
                ["8.500000", "74.000000", "8.500000"],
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
                    TranslateArg::Number(Tag::Double(20.0)),
                ],
            )
        },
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
    let mut world = Fixture::start();
    let mut link = world.server.connect(world.dead);
    for case in CASES {
        if matches!(case.after, After::Kicked) {
            world = Fixture::start();
            link = world.server.connect(world.dead);
        }
        while link.1.try_recv().is_ok() {}
        let before = world.server.at_tick_start(world.seen());
        let runner = match case.runner {
            Runner::Dead => world.dead,
            Runner::Live => world.live,
        };
        let seen = world.seen();
        let (packets, after) = world.server.send_to(
            runner,
            &ServerboundChatCommand {
                command: Bounded(case.line),
            },
            seen,
        );
        let replies = chats(&packets);
        let before = before.take().expect("the dimension ran its tick");
        assert_eq!(replies.first(), Some(&(case.reply)()), "{}", case.line);
        let dead_disconnected = world
            .server
            .app
            .world()
            .get::<ServerSideConnection>(link.0)
            .is_none();
        let After::Stays {
            dead_moves,
            live_moves,
        } = case.after
        else {
            assert!(dead_disconnected, "{}", case.line);
            assert!(after.live == before.live, "{}", case.line);
            continue;
        };
        assert!(!dead_disconnected, "{}", case.line);
        let live_moved = after.live != before.live;
        let dead_moved = after.dead != before.dead;
        assert_eq!(
            (dead_moved, live_moved),
            (dead_moves, live_moves),
            "{}",
            case.line
        );
        assert_eq!(after.dead_mode, before.dead_mode, "{}", case.line);
    }
}
