use std::collections::BTreeMap;

use mcrs_minecraft_item_shape::Saved;
use mcrs_minecraft_item_shape::SavedSeed;
use mcrs_minecraft_item_shape::read_wire;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack_fixtures::{report_names, same, unhex};
use mcrs_minecraft_nbt::BinaryReadGuard;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_wire::Decode;
use serde::Deserialize;
use serde::Deserializer;
use serde::de::DeserializeSeed;

use crate::samples::{VALUE_LEVEL, component, fixture};

#[derive(Deserialize)]
struct SampleFile {
    samples: BTreeMap<String, Vec<Sample>>,
}

#[derive(Deserialize)]
struct Sample {
    json: Option<String>,
    nbt: Option<String>,
    saved_source: Option<String>,
    wire: String,
}

fn saved_read<'de, D: Deserializer<'de>>(kind: &str, saved: D) -> Option<Result<Vec<u8>, String>> {
    let mut value = Vec::new();
    let seed = SavedSeed::new(SHAPES, component(kind), report_names().unwrap(), &mut value)?;
    Some(
        seed.deserialize(saved)
            .map_err(|error| error.to_string())
            .map(|()| value),
    )
}

fn from_json(kind: &str, json: &str) -> Option<Result<Vec<u8>, String>> {
    saved_read(kind, &mut serde_json::Deserializer::from_str(json))
}

fn from_nbt(kind: &str, nbt: &str) -> Option<Result<Vec<u8>, String>> {
    let bytes = unhex(nbt).expect("the sample is hex");
    let tag = NbtTag::decode(&mut &bytes[..]).expect("the sample is network NBT");
    let _binary = BinaryReadGuard::enter();
    saved_read(kind, TagDeserializer(tag))
}

fn wire_read(kind: &str, wire: &str) -> Vec<u8> {
    let wire = unhex(wire).expect("the sample is hex");
    let mut value = Vec::new();
    read_wire(
        &SHAPES,
        component(kind),
        &mut &wire[..],
        VALUE_LEVEL,
        report_names().unwrap(),
        &mut value,
    )
    .expect("the wire read takes each sample");
    value
}

fn saved_tree(kind: &str, value: &[u8]) -> Option<NbtTag> {
    let saved = Saved::new(SHAPES, component(kind), value, report_names().unwrap())?;
    to_nbt_tag(&saved).ok()
}

fn same_value(kind: &str, value: &[u8], expected: &[u8]) -> bool {
    value == expected
        || saved_tree(kind, value)
            .zip(saved_tree(kind, expected))
            .is_some_and(|(left, right)| same(&left, &right))
}

#[test]
fn each_saved_form_of_each_sample_reads_to_the_value_of_its_wire_form() {
    let samples: SampleFile = fixture("item-component-samples.json");
    let mut failures = Vec::new();
    let mut read = 0;
    for (kind, samples) in &samples.samples {
        for sample in samples {
            let json = sample
                .json
                .as_deref()
                .filter(|_| sample.saved_source.is_none())
                .and_then(|json| from_json(kind, json));
            let nbt = sample.nbt.as_deref().and_then(|nbt| from_nbt(kind, nbt));
            for (form, value) in [("json", json), ("nbt", nbt)] {
                let Some(value) = value else {
                    continue;
                };
                read += 1;
                let expected = wire_read(kind, &sample.wire);
                if !value
                    .as_ref()
                    .is_ok_and(|value| same_value(kind, value, &expected))
                {
                    failures.push(format!(
                        "{kind} {form} {}: {value:02x?} != {expected:02x?}",
                        sample.json.as_deref().unwrap_or_default()
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {read}: {failures:#?}",
        failures.len()
    );
}

#[test]
fn inputs_that_differ_only_in_key_order_or_in_repeats_read_to_one_value() {
    let apply = r#"{"effects":[{"id":"minecraft:speed","duration":20}],"probability":0.5,"type":"minecraft:apply_effects"}"#;
    let apply_tag_first = r#"{"type":"minecraft:apply_effects","probability":0.5,"effects":[{"id":"minecraft:speed","duration":20}]}"#;
    let remove =
        r#"{"effects":["minecraft:speed","minecraft:poison"],"type":"minecraft:remove_effects"}"#;
    let remove_tag_first =
        r#"{"type":"minecraft:remove_effects","effects":["minecraft:speed","minecraft:poison"]}"#;
    let consumable = |effects: &str| format!(r#"{{"on_consume_effects":[{effects}]}}"#);
    let slot = |item: &str| format!(r#"{{"slot":0,"item":"minecraft:{item}"}}"#);
    let cases = [
        (
            "minecraft:consumable",
            consumable(apply),
            consumable(apply_tag_first),
        ),
        (
            "minecraft:consumable",
            consumable(remove),
            consumable(remove_tag_first),
        ),
        (
            "minecraft:container",
            format!("[{},{}]", slot("stone"), slot("dirt")),
            format!("[{}]", slot("dirt")),
        ),
        (
            "minecraft:tooltip_display",
            r#"{"hidden_components":["minecraft:lore","minecraft:lore"]}"#.to_owned(),
            r#"{"hidden_components":["minecraft:lore"]}"#.to_owned(),
        ),
    ];
    for (kind, input, equivalent) in cases {
        let value = from_json(kind, &input).expect("the type has a saved seed");
        let expected = from_json(kind, &equivalent).expect("the type has a saved seed");
        assert!(value.is_ok(), "{kind} {input}: {value:?}");
        assert_eq!(value, expected, "{kind} {input}");
    }
}

#[test]
fn a_nested_patch_with_a_repeated_component_type_is_refused() {
    let nested = |components: &str| {
        from_json(
            "minecraft:use_remainder",
            &format!(r#"{{"id":"minecraft:stone","components":{{{components}}}}}"#),
        )
        .expect("use_remainder has a saved seed")
    };
    assert!(nested(r#""minecraft:lore":["a"],"minecraft:max_damage":3"#).is_ok());
    assert!(nested(r#""minecraft:lore":["a"],"minecraft:lore":["b"]"#).is_err());
    assert!(nested(r#""!minecraft:lore":{},"!minecraft:lore":{}"#).is_err());
}
