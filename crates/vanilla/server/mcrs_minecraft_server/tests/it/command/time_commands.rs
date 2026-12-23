use bevy_ecs::entity::Entity;
use mcrs_command::Limits;
use mcrs_minecraft_engine_bus::{GameTime, PacketPayload};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;

use mcrs_minecraft_environment::{ClockTime, WorldClock, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::WorldClock as WorldClockKey;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundSetTime, ClockUpdate};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::{TextContent, TranslateArg};

use crate::host_app::{PlayServer, sent_to};
use crate::support::chats;

use crate::command::commands::{GUEST, anchor_of, command, name, red, said, two_dimensions};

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
fn the_time_command_changes_reads_and_announces_the_clocks() {
    let (mut server, op, _) = two_dimensions(Limits::default());
    a_clock_change_reaches_the_next_stage(&mut server, op);
    command(&mut server, op, "time set 0");
    the_overworld_clock_is_changed_and_read(&mut server, op);
    a_change_from_the_nether_reaches_every_player(&mut server, op);
}

fn a_clock_change_reaches_the_next_stage(server: &mut PlayServer, op: Entity) {
    let ow = || name(OVERWORLD_CLOCK);
    let packets = command(
        server,
        op,
        "execute at @a run time of minecraft:overworld add 10",
    );
    let set = |total: i64| said("commands.time.set.absolute", vec![ow(), total.into()]);
    assert_eq!(chats(&packets), [set(10), set(20), set(30)]);
    assert_eq!(clock(server, OVERWORLD_CLOCK).total_ticks, 30);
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

fn the_overworld_clock_is_changed_and_read(server: &mut PlayServer, op: Entity) {
    let ow = || name(OVERWORLD_CLOCK);

    server.queue(
        op,
        &ServerboundChatCommand {
            command: Bounded("time add 10"),
        },
    );
    let packets = command(server, op, "time add 10");
    assert_eq!(
        chats(&packets),
        [
            said("commands.time.set.absolute", vec![ow(), 10i64.into()]),
            said("commands.time.set.absolute", vec![ow(), 20i64.into()]),
        ],
        "a second command of one tick sees the change of the first"
    );
    assert_eq!(clock(server, OVERWORLD_CLOCK).total_ticks, 20);

    let cases = time_set_cases()
        .into_iter()
        .chain(time_query_and_add_cases())
        .chain(time_pause_and_rate_cases())
        .chain(time_target_and_limit_cases());
    for (line, message, total_ticks, sends) in cases {
        let packets = command(server, op, line);
        assert_eq!(chats(&packets).first(), Some(&message), "{line}");
        assert_eq!(
            clock(server, OVERWORLD_CLOCK).total_ticks,
            total_ticks,
            "{line}"
        );
        let expected = if sends {
            vec![overworld_update(server, total_ticks)]
        } else {
            Vec::new()
        };
        assert_eq!(without_game_time(set_times(&packets)), expected, "{line}");
    }
    let state = clock(server, OVERWORLD_CLOCK);
    assert_eq!((state.rate, state.paused), (2.0, false));
}

fn a_change_from_the_nether_reaches_every_player(server: &mut PlayServer, op: Entity) {
    let guest = anchor_of(server, GUEST);
    command(
        server,
        op,
        "execute in minecraft:the_nether run tp @s 8.5 64 8.5",
    );

    assert_eq!(
        chats(&command(server, op, "time set day")),
        [red(said(
            "commands.time.no_default_clock",
            vec![name("minecraft:the_nether")]
        ))]
    );

    let before = server.app.world().resource::<GameTime>().0;
    let packets = command(server, op, "time query gametime");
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

    let total = clock(server, OVERWORLD_CLOCK).total_ticks;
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
            chats(&sent_to(server.session_of(op).unwrap(), packets.clone())),
            [message],
            "{line}"
        );
        assert_eq!(clock(server, OVERWORLD_CLOCK).total_ticks, total_ticks);
        for player in [op, guest] {
            assert_eq!(
                without_game_time(set_times(&sent_to(
                    server.session_of(player).unwrap(),
                    packets.clone()
                ))),
                [overworld_update(server, total_ticks)],
                "{line}"
            );
        }
    }
    assert_eq!(
        chats(&command(
            server,
            op,
            "time of minecraft:overworld query time"
        )),
        [said(
            "commands.time.query.absolute",
            vec![name(OVERWORLD_CLOCK), 13_000i64.into()]
        )]
    );
}
