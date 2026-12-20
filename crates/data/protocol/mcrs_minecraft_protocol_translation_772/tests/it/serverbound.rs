use mcrs_minecraft_protocol_serverbound::packet_ids::v772 as serverbound_v772;
use mcrs_minecraft_protocol_serverbound::packet_ids::v773 as serverbound_v773;
use mcrs_minecraft_protocol_translation_core::{Frame, Phase};

use crate::harness::{Session, counted, encoded, id, var_int};

const ACCEPT: &str = "mcrs:code_of_conduct/accept";
const DECLINE: &str = "mcrs:code_of_conduct/decline";
const OTHER: &str = "mcrs:other";
const NO_PAYLOAD: u8 = 0;
const TICK_TIME: i32 = 0;

fn click(id: &str) -> Vec<u8> {
    [encoded(&id), vec![NO_PAYLOAD]].concat()
}

#[test]
fn a_click_on_the_rules_dialog_answers_the_code_of_conduct() {
    let mut session = Session::new();
    let got = session.up(
        Phase::Configuration,
        serverbound_v772::configuration_serverbound::CUSTOM_CLICK_ACTION,
        &click(ACCEPT),
    );
    assert_eq!(
        got,
        [(
            serverbound_v773::configuration_serverbound::ACCEPT_CODE_OF_CONDUCT,
            Vec::new()
        )]
    );
    let other = session.up(
        Phase::Configuration,
        serverbound_v772::configuration_serverbound::CUSTOM_CLICK_ACTION,
        &click(OTHER),
    );
    assert_eq!(
        other,
        [(
            serverbound_v773::configuration_serverbound::CUSTOM_CLICK_ACTION,
            click(OTHER)
        )]
    );
    let body = click(DECLINE);
    let mut buf = Vec::new();
    let declined = session.translate_up(
        Phase::Configuration,
        Frame {
            id: serverbound_v772::configuration_serverbound::CUSTOM_CLICK_ACTION,
            body: &body,
        },
        &mut buf,
    );
    assert!(declined.is_err());
}

#[test]
fn a_debug_sample_subscription_becomes_a_subscription_to_the_tick_time() {
    let mut session = Session::new();
    let got = session.up(
        Phase::Game,
        serverbound_v772::play_serverbound::DEBUG_SAMPLE_SUBSCRIPTION,
        &var_int(0),
    );
    assert_eq!(
        got,
        [(
            serverbound_v773::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
            [var_int(1), var_int(TICK_TIME)].concat()
        )]
    );
    assert_eq!(session.counters(), counted(0, 0));
}

fn hashed(protocol: i32, item: &str, component: &str) -> Vec<u8> {
    [
        vec![1],
        var_int(id(protocol, "minecraft:item", item)),
        var_int(1),
        var_int(1),
        var_int(id(protocol, "minecraft:data_component_type", component)),
        0x0102_0304i32.to_be_bytes().to_vec(),
        var_int(0),
    ]
    .concat()
}

#[test]
fn a_container_click_maps_its_item_and_component_ids() {
    let click = |protocol| {
        [
            var_int(1),
            var_int(2),
            3i16.to_be_bytes().to_vec(),
            vec![0],
            var_int(0),
            var_int(1),
            3i16.to_be_bytes().to_vec(),
            hashed(protocol, "minecraft:potion", "minecraft:map_id"),
            hashed(protocol, "minecraft:copper_ingot", "minecraft:lock"),
        ]
        .concat()
    };
    let mut session = Session::new();
    let got = session.up(
        Phase::Game,
        serverbound_v772::play_serverbound::CONTAINER_CLICK,
        &click(772),
    );
    assert_eq!(
        got,
        [(
            serverbound_v773::play_serverbound::CONTAINER_CLICK,
            click(773)
        )]
    );
    assert_eq!(session.counters(), counted(0, 0));
}
