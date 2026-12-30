use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol_clientbound::packet_ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_snbt::parse_tag;

use crate::chunk::changed_state;
use crate::harness::{Session, counted, encoded, id, var_int};

const OVERWORLD: i32 = 0;
const OTHER_CLOCK: i32 = 1;

struct Clock {
    id: i32,
    total: i64,
    partial: f32,
    rate: f32,
}

fn set_time(game_time: i64, clocks: &[Clock]) -> Vec<u8> {
    let mut body = game_time.to_be_bytes().to_vec();
    body.extend(var_int(i32::try_from(clocks.len()).unwrap()));
    for clock in clocks {
        body.extend(var_int(clock.id));
        body.extend(encoded(&VarLong(clock.total)));
        body.extend(clock.partial.to_be_bytes());
        body.extend(clock.rate.to_be_bytes());
    }
    body
}

fn time(game_time: i64, day_time: i64, advances: bool) -> Vec<u8> {
    [
        game_time.to_be_bytes().to_vec(),
        day_time.to_be_bytes().to_vec(),
        vec![u8::from(advances)],
    ]
    .concat()
}

#[test]
fn set_time_writes_the_day_time_of_the_overworld_clock() {
    let clock = |id, total, partial, rate| Clock {
        id,
        total,
        partial,
        rate,
    };
    let sequences: [(&str, Vec<(Vec<u8>, Vec<u8>)>); 3] = [
        (
            "a running clock advances with the game time of each later packet",
            vec![
                (
                    set_time(100, &[clock(OVERWORLD, 1000, 0.5, 1.0)]),
                    time(100, 1000, true),
                ),
                (set_time(110, &[]), time(110, 1010, true)),
                (
                    set_time(120, &[clock(OVERWORLD, 6000, 0.75, 2.0)]),
                    time(120, 6000, true),
                ),
                (set_time(122, &[]), time(122, 6004, true)),
            ],
        ),
        (
            "a stopped clock keeps its day time and does not advance",
            vec![
                (
                    set_time(5, &[clock(OVERWORLD, 18000, 0.0, 0.0)]),
                    time(5, 18000, false),
                ),
                (set_time(500, &[]), time(500, 18000, false)),
            ],
        ),
        (
            "a session without a state of its clock writes day time zero",
            vec![
                (
                    set_time(7, &[clock(OTHER_CLOCK, 300, 0.0, 1.0)]),
                    time(7, 0, false),
                ),
                (set_time(8, &[]), time(8, 0, false)),
            ],
        ),
    ];
    for (name, steps) in sequences {
        let mut session = Session::new();
        for (body, expected) in steps {
            let got = session.down(Phase::Game, source::SET_TIME, &body);
            assert_eq!(got, [(target::SET_TIME, expected)], "{name}");
        }
    }
}

#[test]
fn a_low_disk_space_warning_becomes_a_system_chat_and_game_rule_values_are_dropped() {
    let content = parse_tag(
        r#"{text: "", extra: [{translate: "chunk.toast.lowDiskSpace"}, {text: " "}, {translate: "chunk.toast.lowDiskSpace.description"}]}"#,
    )
    .unwrap();
    let mut session = Session::new();
    let got = session.down(Phase::Game, source::LOW_DISK_SPACE_WARNING, &[]);
    assert_eq!(
        got,
        [(target::SYSTEM_CHAT, [encoded(&content), vec![0]].concat())]
    );
    assert_eq!(session.counters().emulated, 1);
    let rules = [var_int(1), var_int(0), var_int(0)].concat();
    let got = session.down(Phase::Game, source::GAME_RULE_VALUES, &rules);
    assert_eq!(got, []);
    assert_eq!(
        session.counters(),
        mcrs_minecraft_protocol_translation_core::Counters {
            emulated: 1,
            ..counted(1, 0)
        }
    );
}

fn string(value: &str) -> Vec<u8> {
    [
        var_int(i32::try_from(value.len()).unwrap()),
        value.as_bytes().to_vec(),
    ]
    .concat()
}

fn text(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

#[test]
fn a_set_player_team_of_the_source_form_keeps_its_bytes() {
    let options = [
        vec![0b11],
        var_int(1),
        var_int(2),
        var_int(14),
        text(r#"{text: "["}"#),
        text(r#"{text: "]", color: "gold"}"#),
    ]
    .concat();
    let members = [var_int(2), string("alice"), string("bob")].concat();
    let cases: [(&str, Vec<u8>); 4] = [
        (
            "a new team carries its texts and members",
            [
                string("red"),
                vec![0],
                text(r#"{text: "Red team", bold: 1b}"#),
                options.clone(),
                members.clone(),
            ]
            .concat(),
        ),
        (
            "a removed team has no texts",
            [string("red"), vec![1]].concat(),
        ),
        (
            "a changed team carries its texts without members",
            [string("red"), vec![2], text(r#"{text: "Reds"}"#), options].concat(),
        ),
        (
            "new members carry no texts",
            [string("red"), vec![3], members].concat(),
        ),
    ];
    for (name, body) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source::SET_PLAYER_TEAM, &body);
        assert_eq!(got, [(target::SET_PLAYER_TEAM, body)], "{name}");
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}

const SOUND: &str = "minecraft:sound_event";
const PARTICLE: &str = "minecraft:particle_type";
const MINED: i32 = 0;
const CRAFTED: i32 = 1;
const KILLED: i32 = 6;

fn sound(protocol: i32, key: &str) -> Vec<u8> {
    var_int(id(protocol, SOUND, key) + 1)
}

fn particle(protocol: i32, key: &str) -> Vec<u8> {
    var_int(id(protocol, PARTICLE, key))
}

fn explosion(protocol: i32) -> Vec<u8> {
    [
        vec![3; 32],
        vec![1],
        vec![4; 24],
        particle(protocol, "minecraft:poof"),
        sound(protocol, "minecraft:entity.generic.explode"),
        var_int(1),
        particle(protocol, "minecraft:poof"),
        vec![5; 8],
        var_int(2),
    ]
    .concat()
}

fn stats(protocol: i32) -> Vec<u8> {
    [
        var_int(3),
        var_int(MINED),
        var_int(id(protocol, "minecraft:block", "minecraft:torchflower")),
        var_int(4),
        var_int(CRAFTED),
        var_int(id(protocol, "minecraft:item", "minecraft:open_eyeblossom")),
        var_int(5),
        var_int(KILLED),
        var_int(id(protocol, "minecraft:entity_type", "minecraft:zombie")),
        var_int(6),
    ]
    .concat()
}

fn argument(parser: &str, registry: Option<&str>) -> Vec<u8> {
    let parser = id(
        774,
        "minecraft:command_argument_type",
        &format!("minecraft:{parser}"),
    );
    let mut bytes = [var_int(1), vec![2, 0], string("x"), var_int(parser)].concat();
    bytes.extend(registry.map(string).unwrap_or_default());
    bytes.extend(var_int(0));
    bytes
}

#[test]
fn ids_in_play_packets_take_the_1_21_11_form() {
    let session = Session::new();
    let (from, to) = changed_state(&session);
    let state = |state: u32| var_int(i32::try_from(state).unwrap());
    let sound_tail = vec![7; 29];
    let head = vec![6; 46];
    let cases: [(&str, i32, Vec<u8>, i32, Vec<u8>); 6] = [
        (
            "a sound renumbers",
            source::SOUND,
            [
                sound(775, "minecraft:entity.cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
            target::SOUND,
            [
                sound(774, "minecraft:entity.cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
        ),
        (
            "a source-only sound of an entity takes its substitute",
            source::SOUND_ENTITY,
            [
                sound(775, "minecraft:entity.baby_cat.ambient"),
                sound_tail.clone(),
            ]
            .concat(),
            target::SOUND_ENTITY,
            [sound(774, "minecraft:entity.cat.ambient"), sound_tail].concat(),
        ),
        (
            "an explosion maps its particles and its sound",
            source::EXPLODE,
            explosion(775),
            target::EXPLODE,
            explosion(774),
        ),
        (
            "a particle renumbers",
            source::LEVEL_PARTICLES,
            [head.clone(), particle(775, "minecraft:poof")].concat(),
            target::LEVEL_PARTICLES,
            [head.clone(), particle(774, "minecraft:poof")].concat(),
        ),
        (
            "a block particle maps its state",
            source::LEVEL_PARTICLES,
            [head.clone(), particle(775, "minecraft:block"), state(from)].concat(),
            target::LEVEL_PARTICLES,
            [head, particle(774, "minecraft:block"), state(to)].concat(),
        ),
        (
            "statistics map their blocks, items and entity types",
            source::AWARD_STATS,
            stats(775),
            target::AWARD_STATS,
            stats(774),
        ),
    ];
    for (name, source_id, body, target_id, expected) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}

#[test]
fn a_registry_argument_takes_the_form_of_the_held_registry() {
    let cases: [(&str, Vec<u8>, Vec<u8>); 5] = [
        (
            "a resource argument of the world clocks becomes a resource location",
            argument("resource", Some("minecraft:world_clock")),
            argument("resource_location", None),
        ),
        (
            "a resource argument of a held registry keeps its registry",
            argument("resource", Some("minecraft:item")),
            argument("resource", Some("minecraft:item")),
        ),
        (
            "a resource argument of a registry of 1.21.11 that the client does not hold becomes a key",
            argument("resource", Some("minecraft:advancement")),
            argument("resource_key", Some("minecraft:advancement")),
        ),
        (
            "a key argument of a registry of 1.21.11 keeps its type",
            argument("resource_or_tag_key", Some("minecraft:worldgen/structure")),
            argument("resource_or_tag_key", Some("minecraft:worldgen/structure")),
        ),
        (
            "a key argument of a registry that 1.21.11 does not have becomes a resource location",
            argument("resource_key", Some("minecraft:villager_trade")),
            argument("resource_location", None),
        ),
    ];
    for (name, body, expected) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source::COMMANDS, &body);
        assert_eq!(got, [(target::COMMANDS, expected)], "{name}");
        assert_eq!(session.counters(), counted(0, 0), "{name}");
    }
}

fn hover(action: &str, fields: &str) -> String {
    format!(r#"{{text: "x", hover_event: {{action: "{action}", {fields}}}}}"#)
}

#[test]
fn a_hover_maps_its_item_by_field() {
    let cases: [(&str, String, String, u64); 8] = [
        (
            "the item of a hover takes its substitute",
            hover("show_item", r#"id: "minecraft:golden_dandelion""#),
            hover("show_item", r#"id: "minecraft:dandelion""#),
            0,
        ),
        (
            "an added source-only component is removed with a count",
            hover(
                "show_item",
                r#"id: "minecraft:stone", components: {"minecraft:dye": "red"}"#,
            ),
            hover("show_item", r#"id: "minecraft:stone", components: {}"#),
            1,
        ),
        (
            "a removed dye type of a dye is removed with a count",
            hover(
                "show_item",
                r#"id: "minecraft:red_dye", components: {"!minecraft:dye": {}}"#,
            ),
            hover("show_item", r#"id: "minecraft:red_dye", components: {}"#),
            1,
        ),
        (
            "a removed dye type of another item is removed without a count",
            hover(
                "show_item",
                r#"id: "minecraft:stone", components: {"!minecraft:dye": {}}"#,
            ),
            hover("show_item", r#"id: "minecraft:stone", components: {}"#),
            0,
        ),
        (
            "damage types as a list of entries have no 1.21.11 form",
            hover(
                "show_item",
                r##"id: "minecraft:stone", components: {"minecraft:damage_resistant": {types: ["minecraft:in_fire"]}, "minecraft:blocks_attacks": {bypassed_by: "#minecraft:bypasses_shield"}}"##,
            ),
            hover(
                "show_item",
                r##"id: "minecraft:stone", components: {"minecraft:blocks_attacks": {bypassed_by: "#minecraft:bypasses_shield"}}"##,
            ),
            1,
        ),
        (
            "banner patterns keep a tag and lose a list of entries",
            hover(
                "show_item",
                r##"id: "minecraft:stone", components: {"minecraft:provides_banner_patterns": "#minecraft:pattern_item/flower", "provides_banner_patterns": ["minecraft:flower"]}"##,
            ),
            hover(
                "show_item",
                r##"id: "minecraft:stone", components: {"minecraft:provides_banner_patterns": "#minecraft:pattern_item/flower"}"##,
            ),
            1,
        ),
        (
            "a villager variant predicate has no 1.21.11 form",
            hover(
                "show_item",
                r#"id: "minecraft:stone", components: {"minecraft:can_break": {predicates: {"minecraft:villager/variant": "minecraft:plains"}}}"#,
            ),
            hover(
                "show_item",
                r#"id: "minecraft:stone", components: {"minecraft:can_break": {predicates: {}}}"#,
            ),
            1,
        ),
        (
            "the entity type of a hover keeps its key",
            hover(
                "show_entity",
                r#"id: "minecraft:pig", uuid: [I; 1, 2, 3, 4]"#,
            ),
            hover(
                "show_entity",
                r#"id: "minecraft:pig", uuid: [I; 1, 2, 3, 4]"#,
            ),
            0,
        ),
    ];
    for (name, input, expected, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(
            Phase::Game,
            source::SYSTEM_CHAT,
            &[text(&input), vec![0]].concat(),
        );
        assert_eq!(
            got,
            [(target::SYSTEM_CHAT, [text(&expected), vec![0]].concat())],
            "{name}"
        );
        assert_eq!(session.counters(), counted(0, degraded), "{name}");
    }
}
