use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as older;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as newer;
use mcrs_minecraft_protocol_serverbound::packet_ids::v769::play_serverbound as sent_up;
use mcrs_minecraft_protocol_serverbound::packet_ids::v770::play_serverbound as received_up;
use mcrs_minecraft_protocol_translation_core::Phase;

use crate::run::{NEWER, OLDER, Run, encoded, holder, id, item, var};

fn text(value: &str) -> Vec<u8> {
    encoded(NbtTag::String(value.to_string()))
}

#[test]
fn a_team_packet_of_each_method_gets_the_older_rules() {
    let team = |method: u8, older_form: bool| {
        let rules = if older_form {
            [encoded("hideForOtherTeams"), encoded("pushOwnTeam")]
        } else {
            [var(2), var(3)]
        };
        let info = [
            text("d"),
            vec![1],
            rules.concat(),
            var(4),
            text("p"),
            text("s"),
        ]
        .concat();
        let members = [var(1), encoded("m")].concat();
        [
            encoded("t"),
            vec![method],
            if method == 0 || method == 2 {
                info
            } else {
                Vec::new()
            },
            if method == 0 || method > 2 {
                members
            } else {
                Vec::new()
            },
        ]
        .concat()
    };
    for method in 0..5 {
        let sent = Run::new().play(newer::SET_PLAYER_TEAM, &team(method, false));
        let target = if method == 0 || method == 2 {
            older::SET_PLAYER_TEAM
        } else {
            newer::SET_PLAYER_TEAM
        };
        assert_eq!(sent, [(target, team(method, true))], "{method}");
    }
}

#[test]
fn a_player_chat_loses_its_global_index() {
    let rest = [
        vec![2; 16],
        var(0),
        vec![0],
        encoded("hi"),
        vec![0; 16],
        var(0),
        vec![0],
        var(0),
        var(1),
        text("n"),
        vec![0],
    ]
    .concat();
    assert_eq!(
        Run::new().play(newer::PLAYER_CHAT, &[var(5), rest.clone()].concat()),
        [(older::PLAYER_CHAT, rest)]
    );
}

#[test]
fn a_signed_chat_gets_a_zero_checksum() {
    let body = [encoded("hi"), vec![3; 16], vec![0], var(0), vec![0; 3]].concat();
    for (packet, target) in [
        (sent_up::CHAT, received_up::CHAT),
        (
            sent_up::CHAT_COMMAND_SIGNED,
            received_up::CHAT_COMMAND_SIGNED,
        ),
    ] {
        assert_eq!(
            Run::new().frames(Phase::Game, true, packet, &body),
            [(target, [body.clone(), vec![0]].concat())]
        );
    }
}

#[test]
fn a_resource_selector_argument_becomes_a_resource_location() {
    let tree = |parser: Vec<u8>| {
        [
            var(2),
            vec![0],
            var(1),
            var(1),
            vec![2],
            var(0),
            encoded("a"),
            parser,
            var(0),
        ]
        .concat()
    };
    let parser = |protocol, name| var(id(protocol, "command_argument_type", name));
    let selector = [
        parser(NEWER, "resource_selector"),
        encoded("minecraft:test_instance"),
    ]
    .concat();
    assert_eq!(
        Run::new().play(newer::COMMANDS, &tree(selector)),
        [(older::COMMANDS, tree(parser(OLDER, "resource_location")))]
    );
}

#[test]
fn statistics_of_two_eggs_become_one_sum() {
    let used = |protocol| var(id(protocol, "stat_type", "used"));
    let stat = |protocol, key, value| [used(protocol), item(protocol, key), var(value)].concat();
    let sent = [var(2), stat(NEWER, "brown_egg", 3), stat(NEWER, "egg", 4)].concat();
    assert_eq!(
        Run::new().play(newer::AWARD_STATS, &sent),
        [(older::AWARD_STATS, [var(1), stat(OLDER, "egg", 7)].concat())]
    );
}

#[test]
fn a_sound_with_a_source_only_key_is_translated() {
    let sound = |head: Vec<u8>| [head, var(0), vec![0; 12], vec![0; 8], vec![0; 8]].concat();
    let direct = [var(0), encoded("minecraft:block.sand.idle"), vec![0]].concat();
    for (key, expected) in [
        ("block.sand.idle", direct),
        ("block.iron.break", holder(OLDER, "block.metal.break")),
    ] {
        assert_eq!(
            Run::new().play(newer::SOUND, &sound(holder(NEWER, key))),
            [(older::SOUND, sound(expected))],
            "{key}"
        );
    }
}

#[test]
fn the_status_of_a_test_is_not_sent() {
    let mut run = Run::new();
    let body = [text("s"), vec![0]].concat();
    assert_eq!(run.play(newer::TEST_INSTANCE_BLOCK_STATUS, &body), []);
    assert_eq!(run.session.counters.dropped, 1);
}
