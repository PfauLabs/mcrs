use mcrs_minecraft_protocol_clientbound::packet_ids::v772 as clientbound_v772;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773 as clientbound_v773;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::configuration_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{Counters, Phase};
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, counted, encoded, id, var_int};

const RULES: &str = "Be kind.";
const ABSENT: u8 = 0;
const DIALOG: &str = r#"{
    type: "minecraft:confirmation",
    title: "Rules of this server",
    body: {type: "minecraft:plain_message", contents: "Be kind."},
    can_close_with_escape: 0b,
    yes: {label: "Accept", action: {type: "minecraft:custom", id: "mcrs:code_of_conduct/accept"}},
    no: {label: "Decline", action: {type: "minecraft:custom", id: "mcrs:code_of_conduct/decline"}}
}"#;

#[test]
fn a_code_of_conduct_becomes_a_confirmation_dialog() {
    let mut session = Session::new();
    let got = session.down(
        Phase::Configuration,
        source::CODE_OF_CONDUCT,
        &encoded(&RULES),
    );
    assert_eq!(
        got,
        [(target::SHOW_DIALOG, encoded(&parse_tag(DIALOG).unwrap()))]
    );
    assert_eq!(
        session.counters(),
        Counters {
            emulated: 1,
            ..Counters::default()
        }
    );
}

fn registry(name: &str) -> Vec<u8> {
    [
        encoded(&name),
        var_int(1),
        encoded(&"minecraft:overworld"),
        vec![ABSENT],
    ]
    .concat()
}

fn tags(protocol: i32) -> Vec<u8> {
    [
        var_int(1),
        encoded(&"minecraft:block"),
        var_int(1),
        encoded(&"mcrs:hard"),
        var_int(1),
        var_int(id(protocol, "minecraft:block", "minecraft:obsidian")),
    ]
    .concat()
}

#[test]
fn registry_data_passes_a_known_registry_and_prunes_an_unknown_one() {
    let mut session = Session::new();
    let known = registry("minecraft:dimension_type");
    let got = session.down(Phase::Configuration, source::REGISTRY_DATA, &known);
    assert_eq!(got, [(target::REGISTRY_DATA, known)]);
    assert_eq!(session.counters(), counted(0, 0));
    let got = session.down(
        Phase::Configuration,
        source::REGISTRY_DATA,
        &registry("mcrs:unknown"),
    );
    assert_eq!(got, []);
    assert_eq!(
        session.counters(),
        Counters {
            pruned: 1,
            ..Counters::default()
        }
    );
}

#[test]
fn tags_take_the_1_21_8_ids_in_both_phases() {
    let cases = [
        (
            Phase::Configuration,
            source::UPDATE_TAGS,
            target::UPDATE_TAGS,
        ),
        (
            Phase::Game,
            clientbound_v773::play_clientbound::UPDATE_TAGS,
            clientbound_v772::play_clientbound::UPDATE_TAGS,
        ),
    ];
    for (phase, newer, older) in cases {
        let mut session = Session::new();
        let got = session.down(phase, newer, &tags(773));
        assert_eq!(got, [(older, tags(772))], "{phase:?}");
        assert_eq!(session.counters(), counted(0, 0), "{phase:?}");
    }
}
