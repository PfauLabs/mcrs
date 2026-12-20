use mcrs_minecraft_protocol_serverbound::packet_ids::v773::play_serverbound as older;
use mcrs_minecraft_protocol_serverbound::packet_ids::v774::play_serverbound as newer;
use mcrs_minecraft_protocol_translation_core::Phase;

use crate::harness::{Session, counted, id, var_int};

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
            hashed(protocol, "minecraft:trident", "minecraft:consumable"),
        ]
        .concat()
    };
    let mut session = Session::new();
    let got = session.up(Phase::Game, older::CONTAINER_CLICK, &click(773));
    assert_eq!(got, [(newer::CONTAINER_CLICK, click(774))]);
    assert_eq!(session.counters(), counted(0, 0));
}
