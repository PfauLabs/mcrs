use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_serverbound::packet_ids::v778 as serverbound_v778;
use mcrs_minecraft_protocol_translation_core::{
    Malformed, Remaps, Schema, Settings, TranslateError,
};

use crate::driver::{Driver, id, string, var_int};
use crate::serverbound::{click, click_result};

#[derive(Clone, Copy)]
enum Part {
    Byte(u8),
    Var(i32),
    Item(&'static str),
    Component(&'static str),
    Sound(&'static str),
    Key(&'static str),
    Nbt(&'static str),
}

use Part::{Byte, Component, Item, Key, Nbt, Sound, Var};

fn bytes(protocol: i32, parts: &[Part]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        let value = match *part {
            Byte(byte) => {
                out.push(byte);
                continue;
            }
            Var(value) => value,
            Nbt(json) => {
                let tag: NbtTag = serde_json::from_str(json).unwrap();
                tag.encode(&mut out).unwrap();
                continue;
            }
            Key(key) => {
                out.extend(string(key));
                continue;
            }
            Item(key) => id(protocol, "item", key),
            Component(key) => id(protocol, "data_component_type", key),
            Sound(key) => id(protocol, "sound_event", key) + 1,
        };
        out.extend(var_int(value));
    }
    out
}

const FLOAT: [Part; 4] = [Byte(63), Byte(204), Byte(204), Byte(205)];

fn consumable(sound: &[Part]) -> Vec<Part> {
    let mut parts = vec![Component("consumable")];
    parts.extend(FLOAT);
    parts.push(Var(1));
    parts.extend_from_slice(sound);
    parts.extend([Byte(1), Var(0)]);
    parts
}

fn stack(item: &'static str, components: &[Vec<Part>]) -> Vec<Part> {
    let count = i32::try_from(components.len()).unwrap();
    let mut parts = vec![Var(1), Item(item), Var(count), Var(0)];
    parts.extend(components.iter().flatten());
    parts
}

fn down(parts: &[Part]) -> Result<Vec<u8>, TranslateError> {
    let mut records = Driver::play(Settings::default()).down(
        clientbound_v778::play_clientbound::SET_CURSOR_ITEM,
        &bytes(778, parts),
    )?;
    let (id, body) = records.pop().unwrap();
    assert_eq!(
        (id, records.len()),
        (clientbound_v777::play_clientbound::SET_CURSOR_ITEM, 0)
    );
    Ok(body)
}

fn up(input: &[u8]) -> Result<Vec<u8>, TranslateError> {
    let slot = [0x00, 0x24];
    let mut records = Driver::play(Settings::default()).up(
        serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
        &[slot.to_vec(), input.to_vec()].concat(),
    )?;
    let (id, body) = records.pop().unwrap();
    assert_eq!(
        (id, records.len()),
        (
            serverbound_v778::play_serverbound::SET_CREATIVE_MODE_SLOT,
            0
        )
    );
    assert_eq!(body[..2], slot);
    Ok(body[2..].to_vec())
}

fn nested(components: &[Part]) -> Vec<Part> {
    let mut parts = vec![
        Component("container"),
        Var(1),
        Byte(1),
        Item("apple"),
        Var(1),
    ];
    parts.extend_from_slice(components);
    parts
}

type DownCase = (&'static str, Vec<Part>, Result<Vec<Part>, TranslateError>);

fn assert_down(cases: Vec<DownCase>) {
    for (name, input, expected) in cases {
        assert_eq!(
            down(&input),
            expected.map(|parts| bytes(777, &parts)),
            "{name}"
        );
    }
}

#[test]
fn the_down_hop_rewrites_each_id_and_component_of_a_stack() {
    let dispense = vec![Component("dispense_behavior"), Byte(10), Byte(0)];
    let tooltip = |split: &[Part], hidden: &[Part]| {
        let mut parts = vec![Component("tooltip_display")];
        parts.extend_from_slice(split);
        parts.push(Byte(0));
        parts.push(Var(i32::try_from(hidden.len()).unwrap()));
        parts.extend_from_slice(hidden);
        parts
    };
    assert_down(vec![
        ("empty", vec![Var(0)], Ok(vec![Var(0)])),
        ("plain", stack("apple", &[]), Ok(stack("apple", &[]))),
        (
            "synchronized registry",
            stack("apple", &[vec![Component("frog/variant"), Var(2)]]),
            Ok(stack("apple", &[vec![Component("frog/variant"), Var(2)]])),
        ),
        (
            "dispense behavior",
            stack("apple", &[dispense]),
            Ok(stack("apple", &[])),
        ),
        (
            "tooltip display",
            stack(
                "apple",
                &[tooltip(
                    &[Byte(1)],
                    &[Component("dispense_behavior"), Component("container")],
                )],
            ),
            Ok(stack("apple", &[tooltip(&[], &[Component("container")])])),
        ),
        (
            "nested",
            stack(
                "apple",
                &[nested(&[
                    Var(1),
                    Var(0),
                    Component("dispense_behavior"),
                    Byte(10),
                    Byte(0),
                ])],
            ),
            Ok(stack("apple", &[nested(&[Var(0), Var(0)])])),
        ),
    ]);
}

#[test]
fn the_down_hop_rewrites_each_sound_of_a_stack() {
    assert_down(vec![
        (
            "absent sound",
            stack("apple", &[consumable(&[Byte(0)])]),
            Ok(stack(
                "apple",
                &[consumable(&[Sound("intentionally_empty")])],
            )),
        ),
        (
            "present sound",
            stack(
                "apple",
                &[consumable(&[Byte(1), Sound("entity.generic.eat")])],
            ),
            Ok(stack(
                "apple",
                &[consumable(&[Sound("entity.generic.eat")])],
            )),
        ),
        (
            "absent sounds in a lock",
            stack(
                "apple",
                &[vec![
                    Component("lock"),
                    Nbt(r#"{"components":{
                        "minecraft:consumable":{},
                        "minecraft:equippable":{"slot":"head"}
                    }}"#),
                ]],
            ),
            Ok(stack(
                "apple",
                &[vec![
                    Component("lock"),
                    Nbt(r#"{"components":{
                        "minecraft:consumable":{"sound":"minecraft:intentionally_empty"},
                        "minecraft:equippable":{
                            "slot":"head",
                            "equip_sound":"minecraft:intentionally_empty",
                            "shearing_sound":"minecraft:intentionally_empty"
                        }
                    }}"#),
                ]],
            )),
        ),
        (
            "absent sound in a hover",
            stack(
                "apple",
                &[vec![
                    Component("custom_name"),
                    Nbt(r#"{"text":"t","hover_event":{
                        "action":"show_item","id":"minecraft:apple",
                        "components":{"minecraft:consumable":{}}
                    }}"#),
                ]],
            ),
            Ok(stack(
                "apple",
                &[vec![
                    Component("custom_name"),
                    Nbt(r#"{"text":"t","hover_event":{
                        "action":"show_item","id":"minecraft:apple",
                        "components":{"minecraft:consumable":
                            {"sound":"minecraft:intentionally_empty"}}
                    }}"#),
                ]],
            )),
        ),
        (
            "source-only sound",
            stack(
                "apple",
                &[consumable(&[Byte(1), Sound("music_disc.flurry")])],
            ),
            Ok(stack(
                "apple",
                &[consumable(&[
                    Var(0),
                    Key("minecraft:music_disc.flurry"),
                    Byte(0),
                ])],
            )),
        ),
    ]);
}

#[test]
fn the_down_hop_rewrites_the_block_names_in_the_data_of_a_stack() {
    assert_down(vec![(
        "block names in the data of a block entity, an entity and a bee",
        stack(
            "apple",
            &[
                vec![
                    Component("block_entity_data"),
                    Var(1),
                    Nbt(r#"{"Items":[{"id":"minecraft:calcite_pillar"}]}"#),
                ],
                vec![
                    Component("entity_data"),
                    Var(0),
                    Nbt(r#"{"Item":{"id":"minecraft:calcite_pillar"}}"#),
                ],
                vec![
                    Component("bees"),
                    Var(1),
                    Var(0),
                    Nbt(r#"{"Item":{"id":"minecraft:calcite_pillar"}}"#),
                    Var(1),
                    Var(2),
                ],
            ],
        ),
        Ok(stack(
            "apple",
            &[
                vec![
                    Component("block_entity_data"),
                    Var(1),
                    Nbt(r#"{"Items":[{"id":"minecraft:quartz_pillar"}]}"#),
                ],
                vec![
                    Component("entity_data"),
                    Var(0),
                    Nbt(r#"{"Item":{"id":"minecraft:quartz_pillar"}}"#),
                ],
                vec![
                    Component("bees"),
                    Var(1),
                    Var(0),
                    Nbt(r#"{"Item":{"id":"minecraft:quartz_pillar"}}"#),
                    Var(1),
                    Var(2),
                ],
            ],
        )),
    )]);
}

#[test]
fn the_up_hop_restores_a_stack_that_both_versions_have() {
    let tooltip = vec![
        Component("tooltip_display"),
        Byte(1),
        Byte(1),
        Var(1),
        Component("lore"),
    ];
    let cases = [
        stack("apple", &[]),
        stack(
            "apple",
            &[tooltip, consumable(&[Byte(0)]), nested(&[Var(0), Var(0)])],
        ),
        stack(
            "apple",
            &[consumable(&[Byte(1), Sound("entity.generic.eat")])],
        ),
    ];
    for parts in cases {
        let native = bytes(778, &parts);
        let older = down(&parts).unwrap();
        assert_ne!(older, native);
        assert_eq!(up(&older), Ok(native));
    }
    let lock = |components| stack("apple", &[vec![Component("lock"), Nbt(components)]]);
    assert_eq!(
        up(&bytes(
            777,
            &lock(
                r#"{"components":{
                    "minecraft:consumable":{},
                    "minecraft:equippable":{"slot":"head"}
                }}"#
            )
        )),
        Ok(bytes(
            778,
            &lock(
                r#"{"components":{
                    "minecraft:consumable":{"sound":"minecraft:entity.generic.eat"},
                    "minecraft:equippable":{
                        "slot":"head",
                        "equip_sound":"minecraft:item.armor.equip_generic",
                        "shearing_sound":"minecraft:item.shears.snip"
                    }
                }}"#
            )
        ))
    );
}

#[test]
fn the_up_hop_maps_the_ids_of_a_hashed_stack() {
    let hash = [Byte(1), Byte(2), Byte(3), Byte(4)];
    let hashed = |item: Part| {
        let mut parts = vec![item, Var(1), Var(1), Component("bucket_entity_data")];
        parts.extend(hash);
        parts.extend([Var(1), Component("lore")]);
        parts
    };
    let claim = |protocol, parts: &[Part]| [vec![1], bytes(protocol, parts)].concat();
    let up = Remaps::new(Schema::of(777).unwrap(), Schema::of(778).unwrap()).unwrap();
    let cases = [
        (
            claim(777, &hashed(Item("apple"))),
            Ok(vec![(
                serverbound_v778::play_serverbound::CONTAINER_CLICK,
                click(&claim(778, &hashed(Item("apple")))),
            )]),
        ),
        (
            claim(777, &hashed(Var(99_999))),
            Err(TranslateError::MissingMapping {
                domain: up.item.domain(),
                id: 99_999,
            }),
        ),
        (
            claim(777, &[Item("apple"), Var(1), Var(1)]),
            Err(TranslateError::Malformed(Malformed::Body)),
        ),
    ];
    for (carried, expected) in cases {
        assert_eq!(click_result(&carried), expected, "{carried:?}");
    }
}

fn named(components: &'static str) -> Vec<Part> {
    let json = format!(
        r#"{{"text":"t","hover_event":{{
            "action":"show_item","id":"minecraft:apple","components":{components}
        }}}}"#
    );
    vec![Component("custom_name"), Nbt(json.leak())]
}

fn lock(components: &'static str) -> Vec<Part> {
    let json = format!(r#"{{"components":{components}}}"#);
    vec![Component("lock"), Nbt(json.leak())]
}

fn entity_data(components: &'static str) -> Vec<Part> {
    let json = format!(r#"{{"Item":{{"id":"minecraft:apple","components":{components}}}}}"#);
    vec![Component("entity_data"), Var(0), Nbt(json.leak())]
}

fn block_entity_data(components: &'static str) -> Vec<Part> {
    let json = format!(r#"{{"Items":[{{"id":"minecraft:apple","components":{components}}}]}}"#);
    vec![Component("block_entity_data"), Var(1), Nbt(json.leak())]
}

fn bees(components: &'static str) -> Vec<Part> {
    let json = format!(r#"{{"Item":{{"id":"minecraft:apple","components":{components}}}}}"#);
    vec![
        Component("bees"),
        Var(1),
        Var(0),
        Nbt(json.leak()),
        Var(1),
        Var(2),
    ]
}

#[test]
fn the_up_hop_gives_each_sound_in_nbt_its_26_3_meaning() {
    let cases: [(&str, fn(&'static str) -> Vec<Part>); 5] = [
        ("hover in a text", named),
        ("lock", lock),
        ("entity data", entity_data),
        ("block entity data", block_entity_data),
        ("bees", bees),
    ];
    let sounds = [
        (
            r#"{"minecraft:consumable":{},"minecraft:equippable":{"slot":"head"}}"#,
            r#"{"minecraft:consumable":{"sound":"minecraft:entity.generic.eat"},
                "minecraft:equippable":{"slot":"head",
                    "equip_sound":"minecraft:item.armor.equip_generic",
                    "shearing_sound":"minecraft:item.shears.snip"}}"#,
        ),
        (
            r#"{"minecraft:consumable":{"sound":"intentionally_empty"},
                "minecraft:break_sound":"minecraft:intentionally_empty"}"#,
            r#"{"minecraft:consumable":{},
                "minecraft:break_sound":{"sound_id":"minecraft:intentionally_empty"}}"#,
        ),
        (
            r#"{"minecraft:consumable":{"sound":{"sound_id":"minecraft:intentionally_empty"}}}"#,
            r#"{"minecraft:consumable":{"sound":{"sound_id":"minecraft:intentionally_empty"}}}"#,
        ),
    ];
    for (place, carrier) in cases {
        for (source, target) in sounds {
            let sent = bytes(777, &stack("apple", &[carrier(source)]));
            assert_eq!(
                up(&sent),
                Ok(bytes(778, &stack("apple", &[carrier(target)]))),
                "{place}: {source}"
            );
        }
    }
}

#[test]
fn a_hover_with_no_valid_id_or_count_or_uuid_leaves_its_text_going_up() {
    let sent = |protocol, hover: &str| {
        let json = format!(r#"{{"text":"t","hover_event":{hover}}}"#);
        let name = vec![Component("custom_name"), Nbt(json.leak())];
        bytes(protocol, &stack("apple", &[name]))
    };
    let kept = |protocol| {
        let name = vec![Component("custom_name"), Nbt(r#"{"text":"t"}"#)];
        bytes(protocol, &stack("apple", &[name]))
    };
    let refused = [
        r#"{"action":"show_item","id":5}"#,
        r#"{"action":"show_item","count":1}"#,
        r#"{"action":"show_item","id":"minecraft:apple","count":"x"}"#,
        r#"{"action":"show_item","id":"minecraft:apple","count":0}"#,
        r#"{"action":"show_entity","uuid":"00000000-0000-0000-0000-000000000001"}"#,
        r#"{"action":"show_entity","id":5,"uuid":"00000000-0000-0000-0000-000000000001"}"#,
        r#"{"action":"show_entity","id":"minecraft:pig"}"#,
        r#"{"action":"show_entity","id":"minecraft:pig","uuid":"x"}"#,
        r#"{"action":"show_entity","id":"Not An Id","uuid":"00000000-0000-0000-0000-000000000001"}"#,
    ];
    for hover in refused {
        assert_eq!(up(&sent(777, hover)), Ok(kept(778)), "{hover}");
    }
    let valid = [
        r#"{"action":"show_item","id":"minecraft:apple","count":2}"#,
        r#"{"action":"show_entity","id":"minecraft:pig","uuid":"00000000-0000-0000-0000-000000000001"}"#,
    ];
    for hover in valid {
        assert_eq!(up(&sent(777, hover)), Ok(sent(778, hover)), "{hover}");
    }
}
