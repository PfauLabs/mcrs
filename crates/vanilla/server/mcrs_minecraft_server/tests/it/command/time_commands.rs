use bevy_ecs::entity::Entity;
use mcrs_command::Limits;
use mcrs_minecraft_command_tree::CommandNodeKind;
use mcrs_minecraft_engine_bus::{GameTime, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;

use mcrs_minecraft_command_tree::{CommandNode, NumberRange, ParserProperties, SuggestionType};
use mcrs_minecraft_environment::{ClockTime, WorldClock, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundCommands, ClientboundSetTime, ClockUpdate,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::{TextContent, TranslateArg};

use crate::host_app::{self, PlayServer};
use crate::support::chats;

use crate::command::commands::{
    GUEST, OPERATOR, command, name, red, said, sent_tree, start, start_in, suggest, two_dimensions,
};

fn set_times(packets: &[PacketPayload]) -> Vec<ClientboundSetTime> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::SetTime(set_time) => Some(set_time.clone()),
            _ => None,
        })
        .collect()
}

fn clock_id(server: &PlayServer, clock: &str) -> Id<WorldClockKey> {
    server
        .app
        .world()
        .resource::<CurrentRegistries>()
        .registry::<WorldClock>()
        .unwrap()
        .iter()
        .find(|(_, name, _)| name.as_str() == clock)
        .map(|(id, _, _)| id)
        .unwrap()
}

fn clock(server: &PlayServer, clock: &str) -> ClockTime {
    *server
        .app
        .world()
        .resource::<WorldClocks>()
        .get(clock_id(server, clock))
        .unwrap()
}

fn overworld_update(server: &PlayServer, total_ticks: i64) -> ClientboundSetTime {
    ClientboundSetTime {
        game_time: 0,
        clocks: vec![ClockUpdate {
            clock: VarInt(i32::from(clock_id(server, OVERWORLD_CLOCK).number())),
            total_ticks: VarLong(total_ticks),
            partial_tick: 0.0,
            rate: 0.0,
        }],
    }
}

const OVERWORLD_CLOCK: &str = "minecraft:overworld";

#[test]
fn a_clock_change_reaches_the_next_stage_in_another_dimension() {
    let (mut server, op, _) = two_dimensions(Limits::default());
    let ow = || name(OVERWORLD_CLOCK);
    let packets = command(
        &mut server,
        op,
        "execute at @a run time of minecraft:overworld add 10",
    );
    let set = |total: i64| said("commands.time.set.absolute", vec![ow(), total.into()]);
    assert_eq!(chats(&packets), [set(10), set(20), set(30)]);
    assert_eq!(clock(&server, OVERWORLD_CLOCK).total_ticks, 30);
}

fn without_game_time(mut set_times: Vec<ClientboundSetTime>) -> Vec<ClientboundSetTime> {
    for set_time in &mut set_times {
        set_time.game_time = 0;
    }
    set_times
}

fn time_set_cases() -> Vec<(&'static str, Text<Named>, i64, bool)> {
    let ow = || name(OVERWORLD_CLOCK);
    vec![
        (
            "time set 1000",
            said("commands.time.set.absolute", vec![ow(), 1000.into()]),
            1000,
            true,
        ),
        (
            "time set 1000",
            red(said(
                "commands.time.set.already_at_time",
                vec![ow(), 1000.into()],
            )),
            1000,
            false,
        ),
        (
            "time set 1d",
            said("commands.time.set.absolute", vec![ow(), 24_000.into()]),
            24_000,
            true,
        ),
        (
            "time set 5x",
            red(said(
                "commands.time.no_time_marker_found",
                vec![name("minecraft:5x"), ow()],
            )),
            24_000,
            false,
        ),
        (
            "time set -1",
            red(said(
                "commands.time.no_time_marker_found",
                vec![name("minecraft:-1"), ow()],
            )),
            24_000,
            false,
        ),
        (
            "time set day",
            said(
                "commands.time.set.time_marker",
                vec![ow(), name("minecraft:day")],
            ),
            25_000,
            true,
        ),
        (
            "time set day",
            red(said(
                "commands.time.set.already_at_time_marker",
                vec![ow(), name("minecraft:day")],
            )),
            25_000,
            false,
        ),
        (
            "time set minecraft:wake_up_from_sleep",
            said(
                "commands.time.set.time_marker",
                vec![ow(), name("minecraft:wake_up_from_sleep")],
            ),
            48_000,
            true,
        ),
        (
            "time set 50000",
            said("commands.time.set.absolute", vec![ow(), 50_000.into()]),
            50_000,
            true,
        ),
    ]
}

fn time_query_and_add_cases() -> Vec<(&'static str, Text<Named>, i64, bool)> {
    let ow = || name(OVERWORLD_CLOCK);
    vec![
        (
            "time query day",
            said(
                "commands.time.query.timeline",
                vec![name("minecraft:day"), 2000i64.into()],
            ),
            50_000,
            false,
        ),
        (
            "time query day repetition",
            said(
                "commands.time.query.timeline.repetitions",
                vec![name("minecraft:day"), 2i64.into()],
            ),
            50_000,
            false,
        ),
        (
            "time query early_game",
            said(
                "commands.time.query.timeline",
                vec![name("minecraft:early_game"), 50_000i64.into()],
            ),
            50_000,
            false,
        ),
        (
            "time add -3d",
            said("commands.time.set.absolute", vec![ow(), 0i64.into()]),
            0,
            true,
        ),
        (
            "time add 0",
            said("commands.time.set.absolute", vec![ow(), 0i64.into()]),
            0,
            true,
        ),
    ]
}

fn time_pause_and_rate_cases() -> Vec<(&'static str, Text<Named>, i64, bool)> {
    let ow = || name(OVERWORLD_CLOCK);
    vec![
        (
            "time pause",
            said("commands.time.pause", vec![ow()]),
            0,
            true,
        ),
        (
            "time pause",
            red(said("commands.time.pause.already_paused", vec![ow()])),
            0,
            false,
        ),
        (
            "time resume",
            said("commands.time.resume", vec![ow()]),
            0,
            true,
        ),
        (
            "time resume",
            red(said("commands.time.pause.already_running", vec![ow()])),
            0,
            false,
        ),
        (
            "time rate 1",
            red(said(
                "commands.time.rate.already_same",
                vec![ow(), 1.0f32.into()],
            )),
            0,
            false,
        ),
        (
            "time rate 2",
            said("commands.time.rate", vec![ow(), 2.0f32.into()]),
            0,
            true,
        ),
    ]
}

fn time_target_and_limit_cases() -> Vec<(&'static str, Text<Named>, i64, bool)> {
    let ow = || name(OVERWORLD_CLOCK);
    vec![
        (
            "time of minecraft:overworld query time",
            said("commands.time.query.absolute", vec![ow(), 0i64.into()]),
            0,
            false,
        ),
        (
            "time of minecraft:the_end query day",
            red(said(
                "commands.time.wrong_timeline_for_clock",
                vec![name("minecraft:day"), name("minecraft:the_end")],
            )),
            0,
            false,
        ),
        (
            "time of minecraft:the_end set day",
            red(said(
                "commands.time.no_time_marker_found",
                vec![name("minecraft:day"), name("minecraft:the_end")],
            )),
            0,
            false,
        ),
        (
            "time of minecraft:nope query time",
            red(said(
                "argument.resource.not_found",
                vec![name("minecraft:nope"), name("minecraft:world_clock")],
            )),
            0,
            false,
        ),
        (
            "time set 100000d",
            red(said(
                "commands.time.no_time_marker_found",
                vec![name("minecraft:100000d"), ow()],
            )),
            0,
            false,
        ),
        (
            "time add 5",
            said("commands.time.set.absolute", vec![ow(), 5i64.into()]),
            5,
            true,
        ),
    ]
}

#[test]
fn time_changes_and_reads_the_overworld_clock() {
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");
    let ow = || name(OVERWORLD_CLOCK);

    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("time add 10"),
        },
    );
    let packets = command(&mut server, op, "time add 10");
    assert_eq!(
        chats(&packets),
        [
            said("commands.time.set.absolute", vec![ow(), 10i64.into()]),
            said("commands.time.set.absolute", vec![ow(), 20i64.into()]),
        ],
        "a second command of one tick sees the change of the first"
    );
    assert_eq!(clock(&server, OVERWORLD_CLOCK).total_ticks, 20);

    let cases = time_set_cases()
        .into_iter()
        .chain(time_query_and_add_cases())
        .chain(time_pause_and_rate_cases())
        .chain(time_target_and_limit_cases());
    for (line, message, total_ticks, sends) in cases {
        let packets = command(&mut server, op, line);
        assert_eq!(chats(&packets).first(), Some(&message), "{line}");
        assert_eq!(
            clock(&server, OVERWORLD_CLOCK).total_ticks,
            total_ticks,
            "{line}"
        );
        let expected = if sends {
            vec![overworld_update(&server, total_ticks)]
        } else {
            Vec::new()
        };
        assert_eq!(without_game_time(set_times(&packets)), expected, "{line}");
    }
    let state = clock(&server, OVERWORLD_CLOCK);
    assert_eq!((state.rate, state.paused), (2.0, false));
}

fn child<'p, 'a>(
    tree: &'p ClientboundCommands<'a>,
    node: &'p CommandNode<'a>,
    name: &str,
) -> &'p CommandNode<'a> {
    node.children
        .iter()
        .map(|child| &tree.nodes[child.0 as usize])
        .find(|child| match &child.kind {
            CommandNodeKind::Literal(literal) => literal == name,
            CommandNodeKind::Argument { name: argument, .. } => argument == name,
            CommandNodeKind::Root => false,
        })
        .unwrap_or_else(|| panic!("no child {name}"))
}

fn child_names(tree: &ClientboundCommands<'_>, node: &CommandNode<'_>) -> Vec<String> {
    node.children
        .iter()
        .map(|child| match &tree.nodes[child.0 as usize].kind {
            CommandNodeKind::Literal(name) | CommandNodeKind::Argument { name, .. } => {
                name.to_string()
            }
            CommandNodeKind::Root => String::new(),
        })
        .collect()
}

fn argument_wire<'a>(node: &CommandNode<'a>) -> (ParserProperties<'a>, Option<SuggestionType<'a>>) {
    let CommandNodeKind::Argument {
        parser,
        suggestions,
        ..
    } = &node.kind
    else {
        panic!("{node:?}");
    };
    (parser.properties.clone(), suggestions.clone())
}

#[test]
fn the_time_tree_and_its_server_suggestions_follow_the_clock() {
    let mut server = start();
    let (op, packets) = server.join(OPERATOR, "Op");
    let tree = sent_tree(&packets);
    assert_time_tree(&tree);
    assert_time_suggestions(&mut server, op);
}

fn assert_time_tree(tree: &ClientboundCommands<'_>) {
    let root = &tree.nodes[tree.root.0 as usize];
    let time = child(tree, root, "time");
    let sorted = |node| {
        let mut names = child_names(tree, node);
        names.sort();
        names
    };
    assert_eq!(
        sorted(time),
        ["add", "of", "pause", "query", "rate", "resume", "set"]
    );
    assert_eq!(
        sorted(child(tree, time, "query")),
        ["gametime", "time", "timeline"]
    );
    let clock = child(tree, child(tree, time, "of"), "clock");
    assert_eq!(sorted(child(tree, clock, "query")), ["time", "timeline"]);
    let set = child(tree, time, "set");
    assert_eq!(
        child_names(tree, set),
        ["time", "timemarker"],
        "a time is tried before a marker"
    );
    let ask_server = Some(SuggestionType::Key(
        ResourceLocation::read("minecraft:ask_server").unwrap(),
    ));
    let registry =
        |id: &'static str| ParserProperties::Registry(ResourceLocation::read(id).unwrap());
    let cases = [
        (
            child(tree, set, "time"),
            (
                ParserProperties::Time(NumberRange {
                    min: Some(0),
                    max: None,
                }),
                None,
            ),
        ),
        (
            child(tree, set, "timemarker"),
            (ParserProperties::None, ask_server.clone()),
        ),
        (
            child(tree, child(tree, time, "add"), "time"),
            (
                ParserProperties::Time(NumberRange {
                    min: None,
                    max: None,
                }),
                None,
            ),
        ),
        (
            child(tree, child(tree, time, "rate"), "rate"),
            (
                ParserProperties::Float(NumberRange {
                    min: Some(1.0e-5),
                    max: Some(1000.0),
                }),
                None,
            ),
        ),
        (clock, (registry("minecraft:world_clock"), None)),
        (
            child(tree, child(tree, time, "query"), "timeline"),
            (registry("minecraft:timeline"), ask_server.clone()),
        ),
    ];
    for (node, expected) in cases {
        assert_eq!(argument_wire(node), expected, "{node:?}");
    }
}

fn assert_time_suggestions(server: &mut PlayServer, op: Entity) {
    let markers = [
        "minecraft:day",
        "minecraft:midnight",
        "minecraft:night",
        "minecraft:noon",
    ];
    let suggestions: [(&str, &[&str]); 6] = [
        ("/time set ", &markers),
        ("/time of minecraft:overworld set ", &markers),
        ("/time set ni", &["minecraft:night"]),
        ("/time set 1", &["d", "s", "t"]),
        (
            "/time of minecraft:overworld query ",
            &[
                "minecraft:day",
                "minecraft:early_game",
                "minecraft:moon",
                "minecraft:villager_schedule",
                "time",
            ],
        ),
        ("/time of minecraft:the_end set ", &[]),
    ];
    for (text, expected) in suggestions {
        assert_eq!(suggest(server, op, text), expected, "{text}");
    }
}

fn seen_by(
    packets: &[mcrs_minecraft_engine_bus::OutboundPlayerPacket],
    session: PlayerSession,
) -> Vec<PacketPayload> {
    packets
        .iter()
        .filter(|packet| match &packet.target {
            PacketTarget::SinglePlayer(target) => *target == session,
            PacketTarget::PlayerSet(set) => set.contains(&session),
            PacketTarget::AllPlayers => true,
            PacketTarget::AllInDim(_) => false,
        })
        .map(|packet| packet.data.clone())
        .collect()
}

#[test]
fn a_clock_change_in_one_dimension_reaches_every_player() {
    let mut server = start_in(
        &[
            ("minecraft:the_nether", "minecraft:the_nether"),
            ("minecraft:overworld", "minecraft:overworld"),
        ],
        Limits::default(),
    );
    let (op, _) = server.join(OPERATOR, "Op");
    let overworld = host_app::label_of(&server.app, "minecraft:overworld");
    let (guest, _) = server.join_in(overworld, GUEST, "Guest");

    assert_eq!(
        chats(&command(&mut server, op, "time set day")),
        [red(said(
            "commands.time.no_default_clock",
            vec![name("minecraft:the_nether")]
        ))]
    );

    let before = server.app.world().resource::<GameTime>().0;
    let packets = command(&mut server, op, "time query gametime");
    let after = server.app.world().resource::<GameTime>().0;
    let [message] = chats(&packets).try_into().unwrap();
    let TextContent::Translate {
        translate, with, ..
    } = &message.content
    else {
        panic!("{message:?}");
    };
    assert_eq!(translate, "commands.time.query.gametime");
    let [TranslateArg::Number(NbtTag::Long(game_time))] = with.as_slice() else {
        panic!("{with:?}");
    };
    assert!((before..=after).contains(game_time), "{game_time}");

    let total = clock(&server, OVERWORLD_CLOCK).total_ticks;
    let cases = [
        (
            "execute in minecraft:overworld run time add 10",
            said(
                "commands.time.set.absolute",
                vec![name(OVERWORLD_CLOCK), (total + 10).into()],
            ),
            total + 10,
        ),
        (
            "time of minecraft:overworld set night",
            said(
                "commands.time.set.time_marker",
                vec![name(OVERWORLD_CLOCK), name("minecraft:night")],
            ),
            13_000,
        ),
    ];
    for (line, message, total_ticks) in cases {
        server.queue(
            op,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
        let packets = server.ticks_all(3);
        assert_eq!(
            chats(&seen_by(&packets, server.session_of(op).unwrap())),
            [message],
            "{line}"
        );
        assert_eq!(clock(&server, OVERWORLD_CLOCK).total_ticks, total_ticks);
        for player in [op, guest] {
            assert_eq!(
                without_game_time(set_times(&seen_by(
                    &packets,
                    server.session_of(player).unwrap()
                ))),
                [overworld_update(&server, total_ticks)],
                "{line}"
            );
        }
    }
    assert_eq!(
        chats(&command(
            &mut server,
            op,
            "time of minecraft:overworld query time"
        )),
        [said(
            "commands.time.query.absolute",
            vec![name(OVERWORLD_CLOCK), 13_000i64.into()]
        )]
    );
}
