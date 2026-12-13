use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;

use crate::plain_golden::json_of;
use crate::plain_golden::read_json;
use crate::plain_golden::read_saved_value;
use crate::plain_golden::same_json;
use crate::plain_golden::same_value;
use crate::plain_golden::type_of;
use crate::plain_golden::wire_read;
use crate::plain_golden::wire_write;
use mcrs_minecraft_fixtures::unhex;

fn compound(entries: Vec<(&str, NbtTag)>) -> NbtTag {
    let mut compound = NbtCompound::new();
    for (key, value) in entries {
        compound.put(key, value);
    }
    NbtTag::Compound(compound)
}

fn json_from_nbt(kind: &str, tag: NbtTag) -> Option<String> {
    let component = type_of(kind);
    read_saved_value(component, TagDeserializer(tag))
        .ok()
        .map(|value| json_of(component, &value))
}

#[test]
fn a_saved_number_of_another_type_reads_as_the_number_of_the_field() {
    let range = |tag: NbtTag| {
        compound(vec![
            ("sound_id", NbtTag::String("mcrs:custom".into())),
            ("range", tag),
        ])
    };
    let stew = |tag: NbtTag| {
        NbtTag::List(vec![compound(vec![
            ("id", NbtTag::String("minecraft:speed".into())),
            ("duration", tag),
        ])])
    };
    let color = |tag: NbtTag| compound(vec![("custom_color", tag)]);
    let tool = |speed: NbtTag| {
        compound(vec![(
            "rules",
            NbtTag::List(vec![compound(vec![
                ("blocks", NbtTag::String("minecraft:stone".into())),
                ("speed", speed),
            ])]),
        )])
    };
    let cases = [
        (
            "break_sound",
            range(NbtTag::Byte(1)),
            Some(r#"{"sound_id":"mcrs:custom","range":1.0}"#),
        ),
        (
            "suspicious_stew_effects",
            stew(NbtTag::double(3e9)),
            Some(r#"[{"id":"minecraft:speed","duration":2147483647}]"#),
        ),
        (
            "suspicious_stew_effects",
            stew(NbtTag::Byte(1)),
            Some(r#"[{"id":"minecraft:speed","duration":1}]"#),
        ),
        (
            "suspicious_stew_effects",
            stew(NbtTag::List(vec![NbtTag::Int(1), NbtTag::Int(2)])),
            Some(r#"[{"id":"minecraft:speed"}]"#),
        ),
        (
            "potion_contents",
            color(NbtTag::float(1.9)),
            Some(r#"{"custom_color":1}"#),
        ),
        (
            "potion_contents",
            color(NbtTag::Long(2_147_483_648)),
            Some(r#"{"custom_color":-2147483648}"#),
        ),
        (
            "potion_contents",
            color(NbtTag::double(3e9)),
            Some(r#"{"custom_color":2147483647}"#),
        ),
        ("tool", tool(NbtTag::float(f32::INFINITY)), None),
        ("tool", tool(NbtTag::float(f32::NAN)), None),
        ("tool", tool(NbtTag::float(-0.0)), None),
        (
            "tool",
            tool(NbtTag::float(f32::MAX)),
            Some(r#"{"rules":[{"blocks":"minecraft:stone","speed":3.4028235e38}]}"#),
        ),
    ];
    for (kind, tag, expected) in cases {
        let label = format!("{kind} {tag:?}");
        let written = json_from_nbt(kind, tag);
        let matches = match (&written, expected) {
            (Some(written), Some(expected)) => same_json(written, expected),
            (None, None) => true,
            _ => false,
        };
        assert!(matches, "{label}: {written:?}");
    }
}

#[test]
fn a_json_non_number_of_a_lenient_field_reads_as_no_value() {
    for (kind, input, expected) in [
        (
            "break_sound",
            r#"{"sound_id":"mcrs:custom","range":false}"#,
            r#"{"sound_id":"mcrs:custom"}"#,
        ),
        (
            "break_sound",
            r#"{"sound_id":"mcrs:custom","range":{"deep":[1,[2]]}}"#,
            r#"{"sound_id":"mcrs:custom"}"#,
        ),
        (
            "suspicious_stew_effects",
            r#"[{"id":"minecraft:speed","duration":{"nested":[1,2]}},{"id":"minecraft:haste","duration":7}]"#,
            r#"[{"id":"minecraft:speed"},{"id":"minecraft:haste","duration":7}]"#,
        ),
    ] {
        let component = type_of(kind);
        let value = read_json(component, input).unwrap_or_else(|error| panic!("{input}: {error}"));
        assert_eq!(json_of(component, &value), expected, "{input}");
    }
}

#[test]
fn an_enchantment_map_is_equal_in_any_order_and_keeps_its_wire() {
    let enchantments = type_of("enchantments");
    let read = |json: &str| read_json(enchantments, json).expect("the map reads");
    let both = read(r#"{"minecraft:sharpness":5,"minecraft:unbreaking":3}"#);
    let reversed = read(r#"{"minecraft:unbreaking":3,"minecraft:sharpness":5}"#);
    let sharpness = read(r#"{"minecraft:sharpness":5}"#);
    assert!(
        same_value(enchantments, &both, &reversed),
        "the order has no effect"
    );
    assert!(
        !same_value(enchantments, &both, &sharpness),
        "one entry is missing"
    );
    let wire = wire_write(enchantments, &both).expect("the map has a wire form");
    let back = wire_read(enchantments, &wire).expect("the wire form reads");
    assert!(
        same_value(enchantments, &both, &back),
        "the wire keeps the map"
    );
}

#[test]
fn an_enchantment_level_out_of_range_is_refused_in_each_form() {
    let enchantments = type_of("enchantments");
    for wire in ["012100", "01218002"] {
        assert!(wire_read(enchantments, &unhex(wire)).is_err(), "{wire}");
    }
    assert!(read_json(enchantments, r#"{"minecraft:sharpness":0}"#).is_err());
}

#[test]
fn a_one_entry_list_is_the_bare_entry() {
    let damage_resistant = type_of("damage_resistant");
    let bare = read_json(damage_resistant, r#"{"types":"minecraft:lava"}"#).expect("bare");
    let list = read_json(damage_resistant, r#"{"types":["minecraft:lava"]}"#).expect("list");
    assert!(same_value(damage_resistant, &bare, &list));
    let wire = wire_write(damage_resistant, &bare).expect("the value has a wire form");
    let back = wire_read(damage_resistant, &wire).expect("the wire form reads");
    assert!(same_value(damage_resistant, &bare, &back));
}

#[test]
fn an_out_of_range_enum_id_on_the_wire_is_a_decode_error() {
    let equippable = type_of("equippable");
    let head = read_json(equippable, r#"{"slot":"head"}"#).expect("the slot reads");
    let mut wire = wire_write(equippable, &head).expect("the value has a wire form");
    assert_eq!(wire.first(), Some(&4), "the head slot has the id 4");
    if let Some(slot) = wire.first_mut() {
        *slot = 9;
    }
    assert!(wire_read(equippable, &wire).is_err(), "slot 9");

    let modifiers = type_of("attribute_modifiers");
    let entry = read_json(
        modifiers,
        r#"[{"type":"minecraft:armor","id":"mcrs:x","amount":1,"operation":"add_multiplied_total","slot":"saddle","display":{"type":"hidden"}}]"#,
    )
    .expect("the modifier reads");
    let wire = wire_write(modifiers, &entry).expect("the modifier has a wire form");
    let tail = wire.len() - 3;
    assert_eq!(wire.get(tail..), Some(&[2, 10, 1][..]));
    for (offset, id) in [(0, 7), (1, 11), (2, 3)] {
        let mut changed = wire.clone();
        if let Some(byte) = changed.get_mut(tail + offset) {
            *byte = id;
        }
        assert!(
            wire_read(modifiers, &changed).is_err(),
            "id {id} at {offset}"
        );
    }
}

#[test]
fn a_wire_value_that_breaks_its_rule_is_a_decode_error() {
    let long_name = format!("0001054e6f746368000141{}01620000000000", "6e".repeat(65));
    for (kind, wire) in [
        ("fireworks", "ac0200"),
        ("profile", long_name.as_str()),
        ("use_remainder", "00010000"),
        ("use_remainder", "01000000"),
        ("use_remainder", "01640000"),
        ("charged_projectiles", "0101ffffffff0f0000"),
    ] {
        assert!(
            wire_read(type_of(kind), &unhex(wire)).is_err(),
            "{kind} {wire}"
        );
    }
}

#[test]
fn a_wire_value_reads_to_its_saved_form() {
    for (kind, wire, json) in [
        (
            "pot_decorations",
            "0101010000000000",
            r#"{"back":{"id":"minecraft:stone"}}"#,
        ),
        (
            "container",
            "02010101000000",
            r#"[{"slot":0,"item":{"id":"minecraft:stone"}}]"#,
        ),
    ] {
        let component = type_of(kind);
        let value = wire_read(component, &unhex(wire))
            .unwrap_or_else(|error| panic!("{kind} {wire}: {error:?}"));
        assert_eq!(json_of(component, &value), json, "{kind} {wire}");
    }
}

#[test]
fn a_wire_amplifier_out_of_a_byte_takes_the_nearest_limit() {
    let potion = type_of("potion_contents");
    for (amplifier, saved) in [("ac02", 255), ("f9ffffff0f", 0), ("c801", 200)] {
        let wire = unhex(&format!("000001 00 {amplifier} 64 00 01 01 00 00").replace(' ', ""));
        let read =
            wire_read(potion, &wire).unwrap_or_else(|error| panic!("{amplifier}: {error:?}"));
        let expected = read_json(
            potion,
            &format!(
                r#"{{"custom_effects":[{{"id":"minecraft:speed","amplifier":{saved},"duration":100}}]}}"#
            ),
        )
        .expect("the saved form reads");
        assert!(
            same_value(potion, &read, &expected),
            "{amplifier}: {}",
            json_of(potion, &read)
        );
    }
}
