use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_stack_fixtures::same;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use serde::Deserialize;

use crate::plain_golden::hash_of;
use crate::plain_golden::json_of;
use crate::plain_golden::read_golden_input;
use crate::plain_golden::read_json;
use crate::plain_golden::same_value;
use crate::plain_golden::type_of;
use crate::plain_golden::wire_read;
use crate::plain_golden::wire_write;
use mcrs_minecraft_fixtures::unhex;

const UNSETTLED: [(&str, &str); 2] = [
    (
        "can_break",
        r#"{"predicates":{"minecraft:max_stack_size":{"ignored":1}}}"#,
    ),
    ("lock", r#"{"count":{"min":null,"max":3}}"#),
];

#[derive(Deserialize)]
struct Case {
    kind: String,
    input: String,
    json: NbtTag,
    hash: i32,
    wire: String,
    ordered: bool,
}

fn can_break() -> ComponentType {
    type_of("can_break")
}

fn value(component: ComponentType, json: &str) -> Vec<u8> {
    read_json(component, json).unwrap_or_else(|error| panic!("{json}: {error}"))
}

fn tree(json: &str) -> NbtTag {
    serde_json::from_str(json).expect("the walk writes JSON")
}

fn check_case(case: &Case, scratch: &mut HashScratch) -> Result<(), String> {
    let component = type_of(&case.kind);
    let label = format!("{} {}", case.kind, case.input);
    let read = read_golden_input(component, &case.kind, &case.input, &case.json)?;
    let written = json_of(component, &read);
    if !same(&tree(&written), &case.json) {
        return Err(format!("{label}: json {written}"));
    }
    let hash = hash_of(component, read.clone(), scratch);
    if hash != case.hash {
        return Err(format!("{label}: hash {hash}"));
    }

    let bytes = unhex(&case.wire);
    let ours = wire_write(component, &read).map_err(|error| format!("{label}: {error:?}"))?;
    if case.ordered && ours != bytes {
        return Err(format!("{label}: wire {ours:02x?}"));
    }
    let decoded = wire_read(component, &bytes)
        .map_err(|error| format!("{label} from the wire: {error:?}"))?;
    let written = json_of(component, &decoded);
    if !same(&tree(&written), &case.json) {
        return Err(format!("{label} from the wire: json {written}"));
    }
    let hash = hash_of(component, decoded.clone(), scratch);
    if hash != case.hash {
        return Err(format!("{label} from the wire: hash {hash}"));
    }
    let again = wire_write(component, &decoded).map_err(|error| format!("{label}: {error:?}"))?;
    let same_again = if case.ordered {
        again == bytes
    } else {
        wire_read(component, &again).is_ok_and(|reread| same_value(component, &reread, &decoded))
    };
    if same_again {
        Ok(())
    } else {
        Err(format!("{label} re-encoded: {again:02x?}"))
    }
}

#[test]
fn predicates_match_the_vanilla_codecs() {
    let cases: Vec<Case> =
        serde_json::from_str(&fixture("item_predicate").text()).expect("the golden is JSON");
    assert_eq!(cases.len(), 81);
    let mut scratch = HashScratch::default();
    let failures: Vec<String> = cases
        .iter()
        .filter(|case| !UNSETTLED.contains(&(case.kind.as_str(), case.input.as_str())))
        .filter_map(|case| check_case(case, &mut scratch).err())
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
}

fn accepted(kind: &str, inputs: &[&str]) -> Vec<String> {
    let component = type_of(kind);
    inputs
        .iter()
        .filter(|json| read_json(component, json).is_ok())
        .map(|json| (*json).to_owned())
        .collect()
}

#[test]
fn block_predicate_field_errors_are_refused() {
    let accepted = accepted(
        "can_break",
        &[
            "[]",
            r#"[{"nbt":"not a compound"}]"#,
            r#"{"components":{"minecraft:creative_slot_lock":{}}}"#,
        ],
    );
    assert!(accepted.is_empty(), "{accepted:#?}");
}

#[test]
fn component_predicate_ranges_refuse_swapped_bounds() {
    let accepted = accepted(
        "can_break",
        &[
            r#"{"predicates":{"minecraft:damage":{"durability":{"min":5,"max":2}}}}"#,
            r#"{"predicates":{"minecraft:attribute_modifiers":{"modifiers":{"contains":[{"amount":{"min":3,"max":1}}]}}}}"#,
            r#"{"predicates":{"minecraft:attribute_modifiers":{"modifiers":{"contains":[{"amount":{"min":1e300,"max":1e-300}}]}}}}"#,
            r#"{"predicates":{"minecraft:damage":{"durability":{"min":5.1,"max":4.9}}}}"#,
        ],
    );
    assert!(accepted.is_empty(), "{accepted:#?}");
}

#[test]
fn component_predicate_shape_errors_are_refused() {
    let accepted = accepted(
        "can_break",
        &[
            r#"{"predicates":{"minecraft:nope":{}}}"#,
            r#"{"predicates":{"minecraft:damage":"junk"}}"#,
            r#"{"predicates":{"minecraft:damage":[1,2]}}"#,
            r#"{"predicates":{"minecraft:damage":true}}"#,
            r#"{"predicates":{"minecraft:damage":{"durability":{"min":"x"}}}}"#,
            r#"{"predicates":{"minecraft:enchantments":{}}}"#,
            r#"{"predicates":{"minecraft:firework_explosion":{"shape":"nope"}}}"#,
            r#"{"predicates":{"minecraft:villager/variant":{}}}"#,
            r#"{"predicates":{"minecraft:attribute_modifiers":{"modifiers":{"contains":[[]]}}}}"#,
            r#"{"predicates":{"minecraft:firework_explosion":{"has_twinkle":0,"has_trail":1}}}"#,
            r#"{"predicates":{"minecraft:potion_contents":{"effects":{"contains":[{"minecraft:speed":[1,2]}]}}}}"#,
            r#"{"predicates":{"minecraft:potion_contents":{"effects":{"contains":[{"minecraft:speed":{"ambient":1}}]}}}}"#,
            r#"{"predicates":{"minecraft:potion_contents":{"effects":{"count":[["a",1]]}}}}"#,
            r#"{"predicates":{"minecraft:fireworks":{"explosions":{"contains":[[]]}}}}"#,
            r#"{"predicates":{"minecraft:fireworks":{"explosions":[]}}}"#,
            r#"{"predicates":{"minecraft:enchantments":[[]]}}"#,
            r#"{"predicates":{"minecraft:trim":[]}}"#,
            r#"{"predicates":{"minecraft:potion_contents":{"effects":{"contains":[{"minecraft:speed":{},"speed":{}}]}}}}"#,
        ],
    );
    assert!(accepted.is_empty(), "{accepted:#?}");
}

#[test]
fn item_predicate_errors_are_refused() {
    let accepted = accepted(
        "lock",
        &[
            r#"{"count":{"min":5,"max":2}}"#,
            r#"{"predicates":{"minecraft:damage":[1,2]}}"#,
            r#"{"count":true}"#,
        ],
    );
    assert!(accepted.is_empty(), "{accepted:#?}");
}

fn decoded(wire: &[u8]) -> Option<Vec<u8>> {
    wire_read(can_break(), wire).ok()
}

#[test]
fn malformed_predicate_values_are_refused_on_the_wire() {
    for wire in [
        "01000000000101000800046a756e6b",
        "01000000000101000a0a000a6475726162696c6974790300036d696e000000050300036d6178000000020000",
        "010000000001010e0a00",
    ] {
        let value = decoded(&unhex(wire));
        assert!(value.is_none(), "{wire}: {value:02x?}");
    }
}

#[test]
fn the_partial_predicate_list_is_capped_on_the_wire() {
    let mut wire = vec![0x01, 0x00, 0x00, 0x00, 0x00, 65];
    wire.extend(std::iter::repeat_n([0x00, 0x01, 0x0A, 0x00], 65).flatten());
    let value = decoded(&wire);
    assert!(value.is_none(), "{value:02x?}");
}

#[test]
fn predicate_order_does_not_affect_equality() {
    let component = can_break();
    for (a, b) in [
        (
            r#"{"predicates":{"minecraft:damage":{},"minecraft:trim":{}}}"#,
            r#"{"predicates":{"minecraft:trim":{},"minecraft:damage":{}}}"#,
        ),
        (
            r#"{"predicates":{"minecraft:custom_data":{"b":1,"a":2}}}"#,
            r#"{"predicates":{"minecraft:custom_data":{"a":2,"b":1}}}"#,
        ),
        (
            r#"{"nbt":{"b":1,"a":{"y":2,"x":1}}}"#,
            r#"{"nbt":{"a":{"x":1,"y":2},"b":1}}"#,
        ),
    ] {
        let left = value(component, a);
        let right = value(component, b);
        assert!(same_value(component, &left, &right), "{a} and {b}");
        let wire = wire_write(component, &left).expect("a value that reads writes");
        let back = wire_read(component, &wire).expect("a value that writes reads");
        assert!(same_value(component, &back, &left), "{a} on the wire");
    }
    let without = value(
        component,
        r#"{"predicates":{"minecraft:damage":{},"minecraft:trim":{}}}"#,
    );
    let with = value(
        component,
        r#"{"predicates":{"minecraft:damage":{"damage":1},"minecraft:trim":{}}}"#,
    );
    assert!(!same_value(component, &without, &with), "a field differs");
}

#[test]
fn a_predicate_key_reads_with_or_without_its_namespace() {
    let read = |key: &str| {
        value(
            can_break(),
            &format!(r#"{{"predicates":{{"{key}":{{"durability":{{"min":1}}}}}}}}"#),
        )
    };
    assert!(same_value(
        can_break(),
        &read("damage"),
        &read("minecraft:damage")
    ));
}

#[test]
fn an_unknown_field_of_a_predicate_is_ignored() {
    for (with_field, without) in [
        (r#"{"foo":1}"#, "{}"),
        (
            r#"[{"blocks":"minecraft:stone","foo":1}]"#,
            r#"{"blocks":"minecraft:stone"}"#,
        ),
        (
            r#"{"predicates":{"minecraft:damage":{"durability":{"min":1},"foo":1}}}"#,
            r#"{"predicates":{"minecraft:damage":{"durability":{"min":1}}}}"#,
        ),
        (
            r#"{"predicates":{"minecraft:enchantments":[{"enchantments":"minecraft:sharpness","foo":1}]}}"#,
            r#"{"predicates":{"minecraft:enchantments":[{"enchantments":"minecraft:sharpness"}]}}"#,
        ),
    ] {
        assert!(
            same_value(
                can_break(),
                &value(can_break(), with_field),
                &value(can_break(), without)
            ),
            "{with_field}"
        );
    }
}
