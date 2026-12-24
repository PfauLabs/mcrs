use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation_core::Settings;

use crate::allocation::{HOPS, target};
use crate::pipeline::{Pipeline, ZOMBIE, packet, registry_id, var_int};

fn equipment(protocol: i32) -> Vec<u8> {
    let stack = |item| {
        [
            var_int(1),
            var_int(registry_id(protocol, "minecraft:item", item)),
            vec![0, 0],
        ]
        .concat()
    };
    [
        var_int(ZOMBIE),
        vec![0x80],
        stack("minecraft:iron_sword"),
        vec![5],
        stack("minecraft:iron_helmet"),
    ]
    .concat()
}

#[test]
fn pld_eqp_001_each_older_client_gets_the_items_of_its_version() {
    for hop in HOPS {
        let session = hop.session(Settings::default()).unwrap();
        let mut pipeline = Pipeline::play(hop.route(), session);
        pipeline.pump(&packet(
            clientbound_v778::play_clientbound::SET_EQUIPMENT,
            &equipment(778),
        ));
        let protocol = hop.profile().unwrap().protocol();
        assert_eq!(
            pipeline.sent(),
            [(target(hop, "set_equipment"), equipment(protocol))],
            "{hop:?}"
        );
    }
}
