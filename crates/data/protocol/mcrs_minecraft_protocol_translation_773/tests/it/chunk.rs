use mcrs_minecraft_protocol_translation_core::Phase;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_snbt::parse_tag;

use crate::harness::{Session, encoded, id, var_int};

const LIGHT: [u8; 3] = [7, 8, 9];

fn nbt(snbt: &str) -> Vec<u8> {
    encoded(&parse_tag(snbt).unwrap())
}

fn position() -> [u8; 8] {
    ((3i64 << 38) | (4i64 << 12) | 5).to_be_bytes()
}

fn block_entity_type(protocol: i32, key: &str) -> Vec<u8> {
    var_int(id(protocol, "minecraft:block_entity_type", key))
}

fn chunk_with_entity(protocol: i32, nbt: &[u8]) -> Vec<u8> {
    [
        5i32.to_be_bytes().to_vec(),
        (-6i32).to_be_bytes().to_vec(),
        var_int(0),
        var_int(0),
        var_int(1),
        vec![0x35, 0, 64],
        block_entity_type(protocol, "minecraft:decorated_pot"),
        nbt.to_vec(),
        LIGHT.to_vec(),
    ]
    .concat()
}

fn block_entity_data(protocol: i32, nbt: Vec<u8>) -> Vec<u8> {
    [
        position().to_vec(),
        block_entity_type(protocol, "minecraft:sign"),
        nbt,
    ]
    .concat()
}

fn pot(item: &str, components: &str) -> Vec<u8> {
    nbt(&format!(
        r#"{{id: "minecraft:decorated_pot", item: {{id: "{item}", count: 1, components: {{{components}}}}}}}"#
    ))
}

fn sign(item: &str, atlas: &str) -> Vec<u8> {
    nbt(&format!(
        r#"{{front_text: {{messages: [{{text: "a", hover_event: {{action: "show_item", id: "{item}"}}}}, {{type: "object", atlas: "{atlas}", sprite: "minecraft:item/apple"}}]}}}}"#
    ))
}

#[test]
fn a_block_entity_maps_its_texts_and_stacks() {
    let cases: [(&str, i32, Vec<u8>, i32, Vec<u8>, u64); 3] = [
        (
            "the item of a pot takes its substitute and loses a source-only component",
            source::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(
                774,
                &pot(
                    "minecraft:netherite_horse_armor",
                    r#""minecraft:minimum_attack_charge": 0.5f, "minecraft:map_id": 3"#,
                ),
            ),
            target::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(
                773,
                &pot("minecraft:diamond_horse_armor", r#""minecraft:map_id": 3"#),
            ),
            1,
        ),
        (
            "the spear animation of a pot item takes its 1.21.10 name",
            source::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(
                774,
                &pot(
                    "minecraft:stone",
                    r#""minecraft:consumable": {animation: "trident"}"#,
                ),
            ),
            target::LEVEL_CHUNK_WITH_LIGHT,
            chunk_with_entity(
                773,
                &pot(
                    "minecraft:stone",
                    r#""minecraft:consumable": {animation: "spear"}"#,
                ),
            ),
            0,
        ),
        (
            "a block entity update maps the item of a hover and the atlas of a sprite",
            source::BLOCK_ENTITY_DATA,
            block_entity_data(774, sign("minecraft:wooden_spear", "minecraft:items")),
            target::BLOCK_ENTITY_DATA,
            block_entity_data(773, sign("minecraft:trident", "minecraft:blocks")),
            0,
        ),
    ];
    for (name, source_id, body, target_id, expected, degraded) in cases {
        let mut session = Session::new();
        let got = session.down(Phase::Game, source_id, &body);
        assert_eq!(got, [(target_id, expected)], "{name}");
        assert_eq!(session.counters().degraded, degraded, "{name}");
    }
}
