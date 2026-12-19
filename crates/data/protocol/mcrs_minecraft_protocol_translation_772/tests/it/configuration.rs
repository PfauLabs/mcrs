use mcrs_minecraft_protocol_translation_core::ids::v772::configuration_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v773::configuration_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{Counters, Phase};
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, encoded};

const RULES: &str = "Be kind.";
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
