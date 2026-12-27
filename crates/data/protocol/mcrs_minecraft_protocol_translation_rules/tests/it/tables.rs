use mcrs_minecraft_protocol::{PROTOCOL_1_21_9, PROTOCOL_1_21_11};
use mcrs_minecraft_protocol_layout::{KeyTable, LayoutPair};
use mcrs_minecraft_protocol_translation_rules::source_only_in;

#[test]
fn a_key_is_source_only_when_the_older_release_has_no_such_key() {
    let table = [
        (
            "no table in the older release",
            PROTOCOL_1_21_9,
            "minecraft:visual/fog_color",
            true,
        ),
        (
            "a key of no release",
            PROTOCOL_1_21_9,
            "minecraft:none",
            false,
        ),
        (
            "a key of both releases",
            PROTOCOL_1_21_11,
            "minecraft:visual/fog_color",
            false,
        ),
    ];
    for (name, older, key, expected) in table {
        let pair = LayoutPair::above(older);
        let found = source_only_in(pair, KeyTable::EnvironmentAttribute, key);
        assert_eq!(found, expected, "{name}");
    }
}
