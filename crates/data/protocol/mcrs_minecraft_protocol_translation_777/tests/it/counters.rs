use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::Settings;

use crate::clientbound::{named_stack, show_item, spawn};
use crate::configuration::{compound, registry_data};
use crate::driver::{Driver, id, packet, string, var_int};

fn component(key: &str) -> Vec<u8> {
    var_int(id(778, "data_component_type", key))
}

fn apple(components: &[Vec<u8>]) -> Vec<u8> {
    let count = i32::try_from(components.len()).unwrap();
    [
        var_int(1),
        var_int(id(778, "item", "apple")),
        var_int(count),
        var_int(0),
        components.concat(),
    ]
    .concat()
}

fn tooltip(split_lines: u8) -> Vec<u8> {
    [
        component("tooltip_display"),
        vec![split_lines, 0],
        var_int(0),
    ]
    .concat()
}

fn zombie(entries: &[u8]) -> (fn() -> Driver, Vec<Vec<u8>>, Vec<u8>) {
    let zombie = spawn(3, id(778, "entity_type", "zombie"));
    (
        || Driver::player(7),
        vec![packet(source::ADD_ENTITY, &zombie)],
        packet(
            source::SET_ENTITY_DATA,
            &[var_int(3), entries.to_vec()].concat(),
        ),
    )
}

fn play(id: i32, body: &[u8]) -> (fn() -> Driver, Vec<Vec<u8>>, Vec<u8>) {
    (|| Driver::player(7), vec![], packet(id, body))
}

#[test]
fn each_change_of_the_hop_counts_in_its_class() {
    let transfer = [string("example.org"), var_int(25565)].concat();
    let jukebox = [var_int(3), var_int(id(778, "menu", "jukebox")), vec![8, 0]].concat();
    let dispense = [component("dispense_behavior"), vec![10, 0]].concat();
    let hover = show_item("minecraft:stone", &["!minecraft:dispense_behavior"]);
    let sound_set = registry_data("minecraft:block_sound_set", compound(vec![]));
    let rows = [
        (
            "zombie index 19 true",
            zombie(&[19, 8, 1, 20, 1, 5, 0xFF]),
            (0, 1, 0),
        ),
        (
            "zombie index 19 false",
            zombie(&[19, 8, 0, 20, 1, 5, 0xFF]),
            (0, 0, 0),
        ),
        (
            "zombie index 19 alone",
            zombie(&[19, 8, 1, 0xFF]),
            (1, 0, 0),
        ),
        (
            "transfer with a map",
            play(
                source::TRANSFER,
                &[transfer.clone(), var_int(1), string("k"), string("v")].concat(),
            ),
            (0, 1, 0),
        ),
        (
            "transfer without a map",
            play(source::TRANSFER, &[transfer, var_int(0)].concat()),
            (0, 0, 0),
        ),
        (
            "jukebox screen",
            play(source::OPEN_SCREEN, &jukebox),
            (1, 0, 0),
        ),
        (
            "dispense behavior",
            play(source::SET_CURSOR_ITEM, &apple(&[dispense])),
            (0, 1, 0),
        ),
        (
            "split lines false",
            play(source::SET_CURSOR_ITEM, &apple(&[tooltip(0)])),
            (0, 1, 0),
        ),
        (
            "split lines true",
            play(source::SET_CURSOR_ITEM, &apple(&[tooltip(1)])),
            (0, 0, 0),
        ),
        (
            "hover in a stack name",
            play(source::SET_CURSOR_ITEM, &named_stack(778, &hover)),
            (0, 1, 0),
        ),
        (
            "source-only registry",
            (
                || Driver::configuration(Settings::default()),
                vec![],
                sound_set,
            ),
            (0, 0, 1),
        ),
    ];
    for (name, (session, setup, measured), expected) in rows {
        let mut session = session();
        for packet in setup {
            session.send(&packet).unwrap();
        }
        let before = session.counters();
        session.send(&measured).unwrap();
        let after = session.counters();
        let delta = (
            after.dropped - before.dropped,
            after.degraded - before.degraded,
            after.pruned - before.pruned,
        );
        assert_eq!(delta, expected, "{name}");
    }
}
