use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_item_shape_codec::read_wire;
use mcrs_minecraft_item_shape_codec::write_wire;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::hash_stack;
use mcrs_minecraft_item_stack_wire::HashedComponent;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use serde::Deserialize;
use serde::Deserializer;
use serde::de::DeserializeSeed;

use crate::common::ensure;
use crate::shaped::VALUE_LEVEL;
use crate::shaped::component;
use crate::shaped::names;
use crate::shaped::network_nbt;
use crate::shaped::saved_value;
use crate::shaped::shaped_stack;
use mcrs_minecraft_fixtures::unhex;

struct Deviating {
    deviation: &'static str,
    kind: &'static str,
    input: &'static str,
    json: &'static str,
}

const DEVIATING: [Deviating; 1] = [Deviating {
    deviation: "D13",
    kind: "container_loot",
    input: r#"{"loot_table":"minecraft:chests/x","seed":18446744073709551617}"#,
    json: r#"{"loot_table":"minecraft:chests/x","seed":9223372036854775807}"#,
}];

const NOT_READ_FROM_A_DATA_PACK: [(&str, &str); 16] = [
    ("max_stack_size", "16.9"),
    ("map_id", "2.7"),
    ("profile", r#"{"id":[1.9,2,3,4]}"#),
    ("container_loot", r#"{"loot_table":"chests/x","seed":1.9}"#),
    ("container_loot", r#"{"loot_table":"chests/x","seed":1.5}"#),
    (
        "firework_explosion",
        r#"{"shape":"large_ball","colors":[1.9,-2.9],"fade_colors":[],"has_trail":false}"#,
    ),
    (
        "firework_explosion",
        r#"{"shape":"star","colors":[1.5,-2.7],"fade_colors":[3.9]}"#,
    ),
    ("potion_contents", r#"{"custom_color":1.5}"#),
    (
        "suspicious_stew_effects",
        r#"[{"id":"minecraft:speed","duration":1.9}]"#,
    ),
    ("lock", r#"{"count":2147483648}"#),
    ("lock", r#"{"count":1.5}"#),
    ("lock", r#"{"count":-2.5}"#),
    ("lock", r#"{"count":{"min":1.9999,"max":2.0001}}"#),
    (
        "can_break",
        r#"{"predicates":{"minecraft:damage":{"durability":1.5}}}"#,
    ),
    (
        "can_break",
        r#"{"predicates":{"minecraft:damage":{"durability":{"min":5.9,"max":5.1}}}}"#,
    ),
    (
        "container_loot",
        r#"{"loot_table":"minecraft:chests/x","seed":18446744073709551617}"#,
    ),
];

pub(crate) fn read_golden_input(
    component: ComponentType,
    kind: &str,
    input: &str,
    saved: &NbtTag,
) -> Result<Vec<u8>, String> {
    let read = read_json(component, input);
    if !NOT_READ_FROM_A_DATA_PACK.contains(&(kind, input)) {
        return read.map_err(|error| format!("{kind} reads {input}: {error}"));
    }
    let saved = read_saved_value(component, TagDeserializer(saved.view()))
        .map_err(|error| format!("{kind} reads the recorded form of {input}: {error}"))?;
    ensure(
        !read.is_ok_and(|read| same_value(component, &read, &saved)),
        || format!("a data pack file reads {kind} {input} as the game does"),
    )?;
    Ok(saved)
}

const LOW_BITS_ON_THE_WIRE: [(&str, &str); 1] = [(
    "lodestone_tracker",
    r#"{"target":{"dimension":"mcrs:custom","pos":[0,4096,-1]}}"#,
)];

const NBT_ON_THE_WIRE: [&str; 2] = ["map_decorations", "container_loot"];

const OUT_OF_RANGE_IDS: [(&str, &str); 29] = [
    ("rarity", "ffffffff0f"),
    ("fox/variant", "02"),
    ("salmon/size", "ffffffff0f"),
    ("tropical_fish/pattern", "02"),
    ("mooshroom/variant", "02"),
    ("mooshroom/variant", "ffffffff0f"),
    ("rabbit/variant", "06"),
    ("rabbit/variant", "ffffffff0f"),
    ("horse/variant", "07"),
    ("horse/variant", "ffffffff0f"),
    ("llama/variant", "04"),
    ("llama/variant", "ffffffff0f"),
    ("axolotl/variant", "05"),
    ("axolotl/variant", "ffffffff0f"),
    ("rarity", "07"),
    ("map_post_processing", "02"),
    ("map_post_processing", "ffffffff0f"),
    ("dye", "10"),
    ("dye", "ffffffff0f"),
    ("fox/variant", "fdffffff0f"),
    ("salmon/size", "05"),
    ("parrot/variant", "09"),
    ("parrot/variant", "feffffff0f"),
    ("tropical_fish/pattern", "03"),
    ("tropical_fish/pattern", "820a"),
    ("rabbit/variant", "64"),
    ("horse/variant", "0d"),
    ("horse/variant", "f8ffffff0f"),
    ("attack_animation", "0503"),
];

#[derive(Deserialize)]
struct Golden {
    values: Vec<Value>,
    errors: Vec<Failure>,
    decodes: Vec<Decoded>,
    decode_errors: Vec<DecodeFailure>,
}

#[derive(Deserialize)]
struct Value {
    kind: String,
    input: Option<String>,
    value: Option<String>,
    json: Option<String>,
    nbt: Option<String>,
    hash: Option<i32>,
    wire: String,
}

#[derive(Deserialize)]
struct Failure {
    kind: String,
    input: String,
}

#[derive(Deserialize)]
struct Decoded {
    kind: String,
    wire: String,
    json: String,
}

#[derive(Deserialize)]
struct DecodeFailure {
    kind: String,
    wire: String,
}

fn out_of_range_id(case: &(&str, &str)) -> bool {
    OUT_OF_RANGE_IDS.contains(case)
}

fn golden() -> Golden {
    serde_json::from_str(&fixture("item_plain").text()).expect("the golden is JSON")
}

pub(crate) fn type_of(kind: &str) -> ComponentType {
    component(&format!("minecraft:{kind}"))
}

pub(crate) fn read_saved_value<'de, D: Deserializer<'de>>(
    component: ComponentType,
    saved: D,
) -> Result<Vec<u8>, D::Error> {
    let mut value = Vec::new();
    SavedSeed::new(SHAPES, component, names(), &mut value)
        .expect("a persistent type has a saved seed")
        .deserialize(saved)?;
    Ok(value)
}

pub(crate) fn read_json(
    component: ComponentType,
    json: &str,
) -> Result<Vec<u8>, serde_json::Error> {
    read_saved_value(component, &mut serde_json::Deserializer::from_str(json))
}

pub(crate) fn json_of(component: ComponentType, value: &[u8]) -> String {
    let saved = Saved::new(SHAPES, component, value, names()).expect("the type is persistent");
    serde_json::to_string(&saved).expect("the walk writes JSON")
}

pub(crate) fn wire_read(component: ComponentType, wire: &[u8]) -> Result<Vec<u8>, ShapeError> {
    let mut value = Vec::new();
    let mut input = wire;
    read_wire(
        &SHAPES,
        component,
        &mut input,
        VALUE_LEVEL,
        names(),
        &mut value,
        &mut Budget::default(),
    )?;
    assert!(input.is_empty(), "the component ends where its bytes end");
    Ok(value)
}

pub(crate) fn wire_write(component: ComponentType, value: &[u8]) -> Result<Vec<u8>, ShapeError> {
    let mut wire = Vec::new();
    write_wire(&SHAPES, component, value, names(), &mut wire)?;
    Ok(wire)
}

pub(crate) fn same_value(component: ComponentType, left: &[u8], right: &[u8]) -> bool {
    match (
        ValueRef::new(&SHAPES, component, left),
        ValueRef::new(&SHAPES, component, right),
    ) {
        (Some(left), Some(right)) => ValueView::same(left, right),
        _ => false,
    }
}

pub(crate) fn wire_matches(kind: &str, ours: &[u8], vanilla: &[u8]) -> bool {
    if NBT_ON_THE_WIRE.contains(&kind) {
        network_nbt_of(ours).eq_unordered(&network_nbt_of(vanilla))
    } else {
        ours == vanilla
    }
}

fn network_nbt_of(bytes: &[u8]) -> NbtTag {
    network_nbt(
        &bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
    )
}

pub(crate) fn json(text: &str) -> NbtTag {
    free_nbt(&mut serde_json::Deserializer::from_str(text)).expect("the text is JSON")
}

pub(crate) fn same_json(left: &str, right: &str) -> bool {
    json(left).eq_unordered(&json(right))
}

pub(crate) fn hash_of(component: ComponentType, value: Vec<u8>, scratch: &mut HashScratch) -> i32 {
    let stack = shaped_stack(component, value);
    let hashed = hash_stack(Some(&stack), names(), scratch)
        .expect("the stack has a hash")
        .expect("the stack is not empty");
    let [HashedComponent { hash, .. }] = hashed.values[..] else {
        panic!("one component has one hash: {:?}", hashed.values);
    };
    hash
}

struct SeenProfile {
    value: Vec<u8>,
    wire: String,
}

fn check_saved_form_and_hash(
    component: ComponentType,
    row: &Value,
    value: &[u8],
    scratch: &mut HashScratch,
) -> Result<(), String> {
    let kind = &row.kind;
    let input = row.input.as_deref().unwrap_or_default();
    let written = json_of(component, value);
    let expected = row.json.as_deref().expect("a persistent row has JSON");
    ensure(same_json(&written, expected), || {
        format!("{kind} json of {input}: {written} is not {expected}")
    })?;
    let reread = read_json(component, &written)
        .map_err(|error| format!("{kind} rereads {written}: {error}"))?;
    let stable = if kind == "custom_data" {
        let again = json_of(component, &reread);
        let third = read_json(component, &again)
            .map_err(|error| format!("{kind} rereads {again}: {error}"))?;
        same_value(component, &third, &reread)
    } else {
        same_value(component, &reread, value)
    };
    ensure(stable, || format!("{kind} rereads {written}"))?;

    let name = format!("minecraft:{kind}");
    let nbt = saved_value(&shaped_stack(component, value.to_vec()), &name);
    let recorded = network_nbt(row.nbt.as_deref().expect("a persistent row has NBT"));
    ensure(nbt.eq_unordered(&recorded), || {
        format!("{kind} nbt of {input}: {nbt:?} is not {recorded:?}")
    })?;
    let hash = hash_of(component, value.to_vec(), scratch);
    let expected = row.hash.expect("a persistent row has a hash");
    ensure(hash == expected, || {
        format!("{kind} hash of {input}: {hash} is not {expected}")
    })
}

fn check_persistent(
    row: &Value,
    input: &str,
    profiles: &mut Vec<SeenProfile>,
    scratch: &mut HashScratch,
) -> Result<(), String> {
    let kind = &row.kind;
    let component = type_of(kind);
    let expected = row.json.as_deref().expect("a persistent row has JSON");
    let value = read_golden_input(component, kind, input, &json(expected))?;
    if let Some(case) = DEVIATING
        .iter()
        .find(|case| case.kind == kind && case.input == input)
    {
        let value = read_saved_value(component, TagDeserializer(json(input).view()))
            .map_err(|error| format!("{kind} reads {input}: {error}"))?;
        let written = json_of(component, &value);
        return ensure(same_json(&written, case.json), || {
            format!("{}: {kind} json of {input}: {written}", case.deviation)
        });
    }
    let cached_by_the_game = kind == "profile"
        && profiles
            .iter()
            .any(|seen| same_value(component, &seen.value, &value) && seen.wire != row.wire);
    if kind == "profile" {
        profiles.push(SeenProfile {
            value: value.clone(),
            wire: row.wire.clone(),
        });
    }
    if !cached_by_the_game {
        check_saved_form_and_hash(component, row, &value, scratch)?;
    }

    let bytes = unhex(&row.wire);
    let decoded = wire_read(component, &bytes)
        .map_err(|error| format!("{kind} decodes {}: {error:?}", row.wire))?;
    if LOW_BITS_ON_THE_WIRE.contains(&(kind.as_str(), input)) {
        let ours = wire_write(component, &value)
            .map_err(|error| format!("{kind} writes {input}: {error:?}"))?;
        ensure(ours == bytes, || {
            format!("{kind} wire of {input}: {ours:02x?} is not {bytes:02x?}")
        })?;
        return ensure(!same_value(component, &decoded, &value), || {
            format!("{kind} of {input} survives the wire")
        });
    }
    let ours = wire_write(component, &value)
        .map_err(|error| format!("{kind} writes {input}: {error:?}"))?;
    ensure(wire_matches(kind, &ours, &bytes), || {
        format!("{kind} wire of {input}: {ours:02x?} is not {bytes:02x?}")
    })?;
    ensure(same_value(component, &decoded, &value), || {
        format!("{kind} wire decode of {input}")
    })
}

#[test]
fn persistent_values_match_vanilla_in_json_nbt_hash_and_wire() {
    let mut scratch = HashScratch::default();
    let mut profiles = Vec::new();
    let mut failures = Vec::new();
    let mut checked = 0;
    for row in golden().values {
        let Some(input) = &row.input else { continue };
        if let Err(failure) = check_persistent(&row, input, &mut profiles, &mut scratch) {
            failures.push(failure);
        }
        checked += 1;
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(checked, 208, "each persistent row is checked");
}

fn transient_rows(golden: &Golden) -> Vec<(&str, &str, &str)> {
    golden
        .values
        .iter()
        .filter_map(|row| Some((row.kind.as_str(), row.value.as_deref()?, row.wire.as_str())))
        .collect()
}

#[test]
fn transient_values_match_the_vanilla_wire() {
    let golden = golden();
    let rows = transient_rows(&golden);
    let mut read = Vec::new();
    for &(kind, text, wire) in &rows {
        let component = type_of(kind);
        assert!(
            Saved::new(SHAPES, component, &[], names()).is_none(),
            "{kind} is not persistent"
        );
        let bytes = unhex(wire);
        let value =
            wire_read(component, &bytes).unwrap_or_else(|error| panic!("{kind} {text}: {error:?}"));
        assert_eq!(
            wire_write(component, &value).expect("a value that reads writes"),
            bytes,
            "{kind} wire of {text}"
        );
        read.push((kind, text, component, value));
    }
    for (kind, text, component, value) in &read {
        for (other_kind, other_text, _, other) in &read {
            if kind == other_kind {
                assert_eq!(
                    same_value(*component, value, other),
                    text == other_text,
                    "{kind} {text} against {other_text}"
                );
            }
        }
    }
    assert_eq!(read.len(), 6);
}

#[test]
fn rejected_inputs_are_rejected() {
    let mut accepted = Vec::new();
    let golden = golden();
    for row in &golden.errors {
        if let Ok(value) = read_json(type_of(&row.kind), &row.input) {
            accepted.push(format!("{} {}: {value:02x?}", row.kind, row.input));
        }
    }
    assert!(accepted.is_empty(), "{accepted:#?}");
    assert_eq!(golden.errors.len(), 118);
}

#[test]
fn records_read_a_list_no_better_than_vanilla_does() {
    for (kind, tag) in [
        ("enchantable", NbtTag::from(vec![NbtTag::Int(7)])),
        ("enchantable", NbtTag::Int(7)),
        ("villager_food", NbtTag::from(vec![NbtTag::Int(7)])),
        ("attack_animation", NbtTag::List(vec![].into())),
        (
            "attack_animation",
            NbtTag::from(vec![NbtTag::String("stab".into()), NbtTag::Int(10)]),
        ),
        ("interact_animation", NbtTag::Int(6)),
    ] {
        assert!(
            read_saved_value(type_of(kind), TagDeserializer(tag.clone())).is_err(),
            "{kind} read {tag:?}"
        );
    }
}

#[test]
fn wire_values_the_vanilla_constructor_refuses_fail_to_decode() {
    let golden = golden();
    let mut decoded = Vec::new();
    for row in &golden.decode_errors {
        if let Ok(value) = wire_read(type_of(&row.kind), &unhex(&row.wire)) {
            decoded.push(format!("{} {}: {value:02x?}", row.kind, row.wire));
        }
    }
    assert!(decoded.is_empty(), "{decoded:#?}");
    assert_eq!(golden.decode_errors.len(), 10);
}

#[test]
fn out_of_range_wire_ids_decode_as_vanilla_does() {
    let golden = golden();
    let transients = transient_rows(&golden);
    let mut checked = 0;
    for row in &golden.decodes {
        if out_of_range_id(&(row.kind.as_str(), row.wire.as_str())) {
            continue;
        }
        let component = type_of(&row.kind);
        let value = wire_read(component, &unhex(&row.wire))
            .unwrap_or_else(|error| panic!("{} from {}: {error:?}", row.kind, row.wire));
        if Saved::new(SHAPES, component, &value, names()).is_some() {
            let written = json_of(component, &value);
            assert!(
                same_json(&written, &row.json),
                "{} from {}: {written}",
                row.kind,
                row.wire
            );
        } else {
            let &(_, _, wire) = transients
                .iter()
                .find(|(kind, text, _)| *kind == row.kind && *text == row.json)
                .unwrap_or_else(|| panic!("{} {} has a transient row", row.kind, row.json));
            let expected = wire_read(component, &unhex(wire)).expect("the transient row reads");
            assert!(
                same_value(component, &value, &expected),
                "{} from {}",
                row.kind,
                row.wire
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 11);
}

#[test]
fn out_of_range_enum_ids_are_decode_errors() {
    let golden = golden();
    let mut decoded = Vec::new();
    let mut refused = 0;
    for row in &golden.decodes {
        if !out_of_range_id(&(row.kind.as_str(), row.wire.as_str())) {
            continue;
        }
        match wire_read(type_of(&row.kind), &unhex(&row.wire)) {
            Ok(value) => decoded.push(format!("{} {}: {value:02x?}", row.kind, row.wire)),
            Err(_) => refused += 1,
        }
    }
    assert!(decoded.is_empty(), "{decoded:#?}");
    assert_eq!(refused, OUT_OF_RANGE_IDS.len());
}

#[test]
fn a_wire_number_out_of_the_saved_range_reads_but_does_not_write() {
    for (kind, wire) in [
        ("minimum_attack_charge", "80000000"),
        ("minimum_attack_charge", "3fc00000"),
        ("minimum_attack_charge", "7fc00000"),
        ("potion_duration_scale", "bf800000"),
        ("mob_visibility", "029c0180000000"),
    ] {
        let component = type_of(kind);
        let value = wire_read(component, &unhex(wire))
            .unwrap_or_else(|error| panic!("{kind} {wire}: {error:?}"));
        assert_eq!(
            wire_write(component, &value).ok(),
            Some(unhex(wire)),
            "{kind} {wire} to the wire"
        );
        let saved = Saved::new(SHAPES, component, &value, names()).expect("the type is persistent");
        assert!(
            serde_json::to_string(&saved).is_err(),
            "{kind} {wire} to JSON"
        );
        assert!(to_nbt_tag(&saved).is_err(), "{kind} {wire} to NBT");
        let stack = shaped_stack(component, value);
        assert!(
            hash_stack(Some(&stack), names(), &mut HashScratch::default()).is_err(),
            "{kind} {wire} to a hash"
        );
    }
}

#[test]
fn non_finite_floats_cross_the_wire() {
    for (kind, wire, json) in [
        (
            "tool",
            "010201013f800000007f8000000101",
            r#"{"rules":[{"blocks":"minecraft:stone","speed":1.0}],"default_mining_speed":null}"#,
        ),
        (
            "attribute_modifiers",
            "011e066d6372733a787ff0000000000000000000",
            r#"[{"type":"minecraft:scale","id":"mcrs:x","amount":null,"operation":"add_value"}]"#,
        ),
    ] {
        let component = type_of(kind);
        let bytes = unhex(wire);
        let value =
            wire_read(component, &bytes).unwrap_or_else(|error| panic!("{kind}: {error:?}"));
        assert_eq!(json_of(component, &value), json, "{kind}");
        assert_eq!(wire_write(component, &value), Ok(bytes), "{kind}");
    }
    let tool = type_of("tool");
    let value = read_json(tool, r#"{"rules":[],"default_mining_speed":1e40}"#)
        .expect("a float above the largest float reads as infinity");
    let saved = Saved::new(SHAPES, tool, &value, names()).expect("the type is persistent");
    let nbt = to_nbt_tag(&saved).expect("an infinite speed has a saved form");
    assert!(nbt.eq_unordered(&network_nbt(
        "0a05001464656661756c745f6d696e696e675f73706565647f80000009000572756c6573000000000000"
    )));
}
