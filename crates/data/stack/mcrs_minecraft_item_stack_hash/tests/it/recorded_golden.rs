use std::collections::BTreeMap;

use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_stack_fixtures::COMPONENT_TYPES;
use mcrs_minecraft_item_stack_fixtures::same;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use serde::Deserialize;

use crate::common::unhex;
use crate::plain_golden::hash_of;
use crate::plain_golden::json_of;
use crate::plain_golden::read_json;
use crate::plain_golden::read_saved_value;
use crate::plain_golden::same_json;
use crate::plain_golden::same_value;
use crate::plain_golden::type_of;
use crate::plain_golden::wire_matches;
use crate::plain_golden::wire_read;
use crate::plain_golden::wire_write;
use crate::shaped::names;
use crate::shaped::network_nbt;
use crate::shaped::saved_value;
use crate::shaped::shaped_stack;

const RECORD_KINDS: [(&str, &str); 25] = [
    ("use_effects", "use_effects"),
    ("cmd", "custom_model_data"),
    ("tooltip_style", "tooltip_style"),
    ("tooltip", "tooltip_display"),
    ("food", "food"),
    ("cooldown", "use_cooldown"),
    ("weapon", "weapon"),
    ("attack_range", "attack_range"),
    ("block_state", "block_state"),
    ("item_model", "item_model"),
    ("writable", "writable_book_content"),
    ("written", "written_book_content"),
    ("profile", "profile"),
    ("lodestone", "lodestone_tracker"),
    ("explosion", "firework_explosion"),
    ("fireworks", "fireworks"),
    ("bucket", "bucket_entity_data"),
    ("map_dec", "map_decorations"),
    ("debug", "debug_stick_state"),
    ("recipes", "recipes"),
    ("loot", "container_loot"),
    ("compostable", "compostable"),
    ("cooking", "cooking_fuel"),
    ("brewing", "brewing_fuel"),
    ("note_block_sound", "note_block_sound"),
];

const RECORD_INPUTS: [(&str, &str); 17] = [
    (
        "use_effects_default",
        r#"{"can_sprint":false,"interact_vibrations":true,"speed_multiplier":0.2}"#,
    ),
    (
        "cmd_full",
        r#"{"floats":[1.5,-2.0],"flags":[true,false],"strings":["a","b"],"colors":[16711680,[0.0,1.0,0.0]]}"#,
    ),
    (
        "tooltip_full",
        r#"{"hide_tooltip":true,"hidden_components":["minecraft:enchantments","lore","minecraft:enchantments","creative_slot_lock"]}"#,
    ),
    ("note_block_sound", r#""block.bell.use""#),
    (
        "writable_full",
        r#"{"pages":["hello",{"raw":"raw","filtered":"filtered"}]}"#,
    ),
    ("written_min", r#"{"title":"T","author":"me"}"#),
    ("profile_name", r#""Notch""#),
    (
        "profile_partial_props",
        r#"{"name":"Steve","properties":{"textures":["v1","v2"]},"model":"wide"}"#,
    ),
    (
        "profile_interleaved",
        r#"{"id":[1,2,3,4],"name":"Steve","properties":[{"name":"x","value":"1"},{"name":"textures","value":"t"},{"name":"x","value":"2"}]}"#,
    ),
    (
        "profile_partial_interleaved",
        r#"{"name":"Steve","properties":[{"name":"x","value":"1"},{"name":"textures","value":"t","signature":"s"},{"name":"x","value":"2"}]}"#,
    ),
    ("lodestone_default", r#"{"tracked":true}"#),
    (
        "explosion_float_colors",
        r#"{"shape":"star","colors":[1.5,-2.7],"fade_colors":[3.9]}"#,
    ),
    ("fireworks_big", r#"{"flight_duration":300}"#),
    ("recipes_two", r#"["minecraft:stone","oak_planks"]"#),
    (
        "loot_min",
        r#"{"loot_table":"minecraft:chests/simple_dungeon","seed":0}"#,
    ),
    ("loot_float_seed", r#"{"loot_table":"chests/x","seed":1.5}"#),
    ("compostable_const", r#"{"layers":3}"#),
];

struct Recorded {
    case: String,
    kind: String,
    input: Option<String>,
    json: String,
    nbt: String,
    hash: i32,
    wire: String,
}

struct Refused {
    kind: String,
    input: String,
}

fn field<'a>(fields: &'a BTreeMap<String, String>, case: &str, name: &str) -> &'a str {
    fields
        .get(name)
        .unwrap_or_else(|| panic!("{case} has its {name}"))
}

fn recorded(
    case: &str,
    kind: &str,
    input: Option<&str>,
    fields: &BTreeMap<String, String>,
) -> Recorded {
    Recorded {
        case: case.to_owned(),
        kind: kind.to_owned(),
        input: input.map(str::to_owned),
        json: field(fields, case, "json").to_owned(),
        nbt: field(fields, case, "nbt").to_owned(),
        hash: field(fields, case, "hash")
            .parse()
            .expect("the hash is a number"),
        wire: field(fields, case, "wire").to_owned(),
    }
}

fn labelled(text: &str, separator: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut cases: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for line in text.lines().filter(|line| !line.starts_with("id ")) {
        let (case, rest) = line.split_once(' ').expect("a line names its case");
        let (name, value) = rest.split_once(separator).unwrap_or((rest, ""));
        cases
            .entry(case.to_owned())
            .or_default()
            .insert(name.to_owned(), value.to_owned());
    }
    cases
}

fn holder_kind(case: &str) -> String {
    std::iter::successors(Some(case), |prefix| {
        prefix.rsplit_once('_').map(|(head, _)| head)
    })
    .flat_map(|prefix| [prefix.to_owned(), prefix.replace('_', "/")])
    .find(|kind| COMPONENT_TYPES.contains(&kind.as_str()))
    .unwrap_or_else(|| panic!("{case} names a component type"))
}

fn holders() -> Vec<Recorded> {
    labelled(&fixture("item_holders").text(), " ")
        .iter()
        .filter_map(|(case, fields)| {
            let input = fields.get("in")?;
            Some(recorded(case, &holder_kind(case), Some(input), fields))
        })
        .collect()
}

fn record_kind(case: &str) -> &'static str {
    RECORD_KINDS
        .iter()
        .find(|(prefix, _)| case.starts_with(prefix))
        .map_or_else(|| panic!("{case} names a record"), |(_, kind)| *kind)
}

fn records() -> (Vec<Recorded>, Vec<String>) {
    let mut values = Vec::new();
    let mut errors = Vec::new();
    let cases = labelled(&fixture("item_records").text(), " = ");
    for (case, input) in RECORD_INPUTS {
        let fields = cases
            .get(case)
            .unwrap_or_else(|| panic!("{case} is recorded"));
        values.push(recorded(case, record_kind(case), Some(input), fields));
    }
    for (case, fields) in cases {
        if case.starts_with("sign_") {
            continue;
        }
        if fields.contains_key("error") {
            errors.push(case);
        } else {
            values.push(recorded(&case, record_kind(&case), None, &fields));
        }
    }
    (values, errors)
}

fn registry_refs() -> (Vec<Recorded>, Vec<Refused>) {
    let mut values = Vec::new();
    let mut refused = Vec::new();
    let text = fixture("item_registry_refs").text();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(rest) = line.strip_prefix("sample minecraft:") else {
            continue;
        };
        let (kind, input) = rest.split_once(' ').expect("a sample has an input");
        let mut fields = BTreeMap::new();
        while let Some(field) = lines.peek().and_then(|next| next.strip_prefix("  ")) {
            let (name, value) = field.split_once(' ').unwrap_or((field, ""));
            fields.insert(name.to_owned(), value.to_owned());
            lines.next();
        }
        if fields.contains_key("error") {
            refused.push(Refused {
                kind: kind.to_owned(),
                input: input.to_owned(),
            });
        } else {
            values.push(recorded(input, kind, Some(input), &fields));
        }
    }
    (values, refused)
}

#[derive(Deserialize)]
struct NestedGolden {
    cases: Vec<NestedCase>,
}

#[derive(Deserialize)]
struct NestedCase {
    name: String,
    kind: String,
    json: String,
    nbt: String,
    wire: String,
    hash: i32,
}

const SPARSE_CONTAINER: &str = r#"[{"slot":3,"item":"minecraft:apple"},{"slot":0,"item":{"id":"minecraft:stone","count":64}},{"slot":3,"item":{"id":"minecraft:diamond_sword","count":3,"components":{"max_stack_size":16,"damage":7,"custom_name":"named","unbreakable":{},"!repair_cost":{}}}}]"#;

fn nested() -> Vec<Recorded> {
    let golden: NestedGolden =
        serde_json::from_str(&fixture("item_nested").text()).expect("the golden is JSON");
    golden
        .cases
        .into_iter()
        .flat_map(|case| {
            let sparse = (case.name == "container_sparse").then(|| Recorded {
                input: Some(SPARSE_CONTAINER.to_owned()),
                ..recorded_case(&case)
            });
            [Some(recorded_case(&case)), sparse]
        })
        .flatten()
        .collect()
}

fn recorded_case(case: &NestedCase) -> Recorded {
    Recorded {
        kind: case
            .kind
            .strip_prefix("minecraft:")
            .expect("a kind has the namespace")
            .to_owned(),
        input: Some(case.json.clone()),
        case: case.name.clone(),
        json: case.json.clone(),
        nbt: case.nbt.clone(),
        hash: case.hash,
        wire: case.wire.clone(),
    }
}

fn ensure(holds: bool, failure: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(failure()) }
}

fn check(row: &Recorded, scratch: &mut HashScratch) -> Result<(), String> {
    let Recorded { case, kind, .. } = row;
    let component = type_of(kind);
    let recorded = network_nbt(&row.nbt);
    let value = match &row.input {
        Some(input) => read_json(component, input)
            .map_err(|error| format!("{case}: {kind} reads {input}: {error}"))?,
        None => read_saved_value(component, TagDeserializer(&recorded))
            .map_err(|error| format!("{case}: reads the recorded NBT: {error}"))?,
    };
    let written = json_of(component, &value);
    ensure(same_json(&written, &row.json), || {
        format!("{case}: json {written} is not {}", row.json)
    })?;
    let reread = read_json(component, &row.json)
        .map_err(|error| format!("{case}: rereads {}: {error}", row.json))?;
    let rewritten = json_of(component, &reread);
    ensure(same_json(&rewritten, &row.json), || {
        format!("{case}: the recorded JSON writes {rewritten}")
    })?;

    let saved = |value: &[u8]| {
        saved_value(
            &shaped_stack(component, value.to_vec()),
            &format!("minecraft:{kind}"),
        )
    };
    let nbt = saved(&value);
    ensure(same(&nbt, &recorded), || {
        format!("{case}: nbt {nbt:?} is not {recorded:?}")
    })?;
    let from_nbt = read_saved_value(component, TagDeserializer(&recorded))
        .map_err(|error| format!("{case}: reads the recorded NBT: {error}"))?;
    let expected = if row.json.contains("-0.0") {
        let positive_zero = row.json.replace("-0.0", "0.0");
        read_json(component, &positive_zero)
            .map_err(|error| format!("{case}: reads {positive_zero}: {error}"))?
    } else {
        value.clone()
    };
    ensure(same_value(component, &from_nbt, &expected), || {
        format!("{case}: the recorded NBT reads to another value")
    })?;

    let hash = hash_of(component, value.clone(), scratch);
    ensure(hash == row.hash, || {
        format!("{case}: hash {hash} is not {}", row.hash)
    })?;

    let vanilla = unhex(&row.wire);
    let ours =
        wire_write(component, &value).map_err(|error| format!("{case}: writes: {error:?}"))?;
    ensure(wire_matches(kind, &ours, &vanilla), || {
        format!("{case}: wire {ours:02x?} is not {}", row.wire)
    })?;
    let decoded = wire_read(component, &vanilla)
        .map_err(|error| format!("{case}: decodes {}: {error:?}", row.wire))?;
    ensure(same_value(component, &decoded, &value), || {
        format!("{case}: the recorded wire reads to another value")
    })
}

fn check_all(rows: &[Recorded]) -> Vec<String> {
    let mut scratch = HashScratch::default();
    rows.iter()
        .filter_map(|row| check(row, &mut scratch).err())
        .collect()
}

#[test]
fn every_recorded_holder_matches_vanilla_in_json_nbt_hash_and_wire() {
    let rows = holders();
    assert_eq!(rows.len(), 39);
    let failures = check_all(&rows);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_recorded_record_matches_vanilla_in_json_nbt_hash_and_wire() {
    let (rows, errors) = records();
    assert_eq!((rows.len(), errors.len()), (76, 10));
    let failures = check_all(&rows);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_recorded_registry_reference_matches_vanilla_in_json_nbt_hash_and_wire() {
    let (rows, refused) = registry_refs();
    assert_eq!(rows.len() + refused.len(), 78);
    let mut failures = check_all(&rows);
    failures.extend(
        refused
            .iter()
            .filter(|row| read_json(type_of(&row.kind), &row.input).is_ok())
            .map(|row| format!("{} accepts {}", row.kind, row.input)),
    );
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_recorded_nested_stack_matches_vanilla_in_json_nbt_hash_and_wire() {
    let rows = nested();
    assert_eq!(rows.len(), 14);
    let failures = check_all(&rows);
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_recorded_inline_holder_keeps_its_vanilla_wire_or_is_the_painting_deviation() {
    let cases = labelled(&fixture("item_holders").text(), " ");
    let inline: Vec<(&String, &String)> = cases
        .iter()
        .filter(|(_, fields)| !fields.contains_key("in"))
        .filter_map(|(case, fields)| Some((case, fields.get("wire")?)))
        .collect();
    assert_eq!(inline.len(), 4);
    for (case, wire) in inline {
        let kind = holder_kind(case);
        let component = type_of(&kind);
        let bytes = unhex(wire);
        if kind == "painting/variant" {
            assert!(
                wire_read(component, &bytes).is_err(),
                "{case} is deviation D14"
            );
            continue;
        }
        let value =
            wire_read(component, &bytes).unwrap_or_else(|error| panic!("{case}: {error:?}"));
        assert_eq!(wire_write(component, &value), Ok(bytes), "{case}");
        let saved = Saved::new(SHAPES, component, &value, names());
        assert!(
            saved.is_none_or(|saved| serde_json::to_string(&saved).is_err()),
            "{case} has no saved form"
        );
    }
}
