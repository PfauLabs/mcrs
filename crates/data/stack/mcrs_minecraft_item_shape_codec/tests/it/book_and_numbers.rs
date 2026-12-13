use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape_codec::{Saved, SavedSeed, read_wire, write_wire};
use mcrs_minecraft_item_stack_fixtures::report_names;
use serde::de::DeserializeSeed;

use crate::samples::{VALUE_LEVEL, component};

fn read_json(kind: &str, json: &str) -> Result<Vec<u8>, String> {
    let mut value = Vec::new();
    let seed = SavedSeed::new(SHAPES, component(kind), report_names().unwrap(), &mut value)
        .expect("the component has a saved form");
    seed.deserialize(&mut serde_json::Deserializer::from_str(json))
        .map_err(|error| error.to_string())?;
    Ok(value)
}

fn write_json(kind: &str, value: &[u8]) -> String {
    let saved = Saved::new(SHAPES, component(kind), value, report_names().unwrap())
        .expect("the component has a saved form");
    serde_json::to_string(&saved).expect("a value has a saved form")
}

fn read_hex(kind: &str, wire: &str) -> Result<Vec<u8>, String> {
    let wire = unhex(wire);
    let mut value = Vec::new();
    read_wire(
        &SHAPES,
        component(kind),
        &mut &wire[..],
        VALUE_LEVEL,
        report_names().unwrap(),
        &mut value,
    )
    .map_err(|error| error.to_string())?;
    Ok(value)
}

fn write_hex(kind: &str, value: &[u8]) -> String {
    let mut wire = Vec::new();
    write_wire(
        &SHAPES,
        component(kind),
        value,
        report_names().unwrap(),
        &mut wire,
    )
    .unwrap();
    wire.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn book(page: &str) -> String {
    format!(r#"{{"title":"t","author":"a","pages":[{page}]}}"#)
}

fn quoted(unit: &str, count: usize) -> String {
    format!("\"{}\"", unit.repeat(count))
}

fn seed(number: &str) -> String {
    format!(r#"{{"loot_table":"minecraft:chests/x","seed":{number}}}"#)
}

#[test]
fn a_json_number_keeps_the_low_bits_of_its_value() {
    let cases = [
        (
            "minecraft:container_loot",
            seed("1e19"),
            seed("-8446744073709551616"),
        ),
        (
            "minecraft:container_loot",
            seed("1.0e19"),
            seed("-8446744073709551616"),
        ),
        (
            "minecraft:container_loot",
            seed("10000000000000000000"),
            seed("-8446744073709551616"),
        ),
        (
            "minecraft:container_loot",
            seed("1.5e19"),
            seed("-3446744073709551616"),
        ),
        (
            "minecraft:container_loot",
            seed("9.3e18"),
            seed("-9146744073709551616"),
        ),
        (
            "minecraft:container_loot",
            seed("-1e19"),
            seed("8446744073709551616"),
        ),
        (
            "minecraft:container_loot",
            seed("18446744073709551617"),
            seed("9223372036854775807"),
        ),
        (
            "minecraft:map_id",
            "3000000000".to_owned(),
            "-1294967296".to_owned(),
        ),
        (
            "minecraft:map_id",
            "3000000000.5".to_owned(),
            "-1294967296".to_owned(),
        ),
        (
            "minecraft:map_id",
            "1e10".to_owned(),
            "1410065408".to_owned(),
        ),
        (
            "minecraft:map_id",
            "-3e9".to_owned(),
            "1294967296".to_owned(),
        ),
        ("minecraft:map_id", "3.5".to_owned(), "3".to_owned()),
    ];
    let mut failures = Vec::new();
    for (kind, input, expected) in cases {
        let written = read_json(kind, &input).map(|value| write_json(kind, &value));
        if written.as_deref() != Ok(expected.as_str()) {
            failures.push(format!("{kind} {input}: {written:?} != {expected}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_page_of_the_written_book_has_at_most_32767_code_units_of_compact_json() {
    let accepted = [
        quoted("a", 32765),
        format!(r#"{{"text":"{}"}}"#, "a".repeat(32765)),
        quoted("\\\"", 16382),
        quoted("\\n", 16382),
        quoted("\\u0001", 5460),
        quoted("<", 32765),
        quoted("\u{7f}", 32765),
        quoted("é", 32765),
    ];
    let refused = [
        quoted("a", 32766),
        quoted("\\\"", 16383),
        quoted("\\u0001", 5461),
        quoted("\u{2028}", 5461),
        quoted("\u{1F600}", 16383),
        format!(r#"{{"raw":"x","filtered":{}}}"#, quoted("a", 32766)),
    ];
    let mut failures = Vec::new();
    for page in &accepted {
        if read_json("minecraft:written_book_content", &book(page)).is_err() {
            failures.push(format!(
                "accepted {}",
                page.chars().take(12).collect::<String>()
            ));
        }
    }
    for page in &refused {
        if read_json("minecraft:written_book_content", &book(page)).is_ok() {
            failures.push(format!(
                "refused {}",
                page.chars().take(12).collect::<String>()
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_bucket_entity_data_reads_a_snbt_string_of_a_compound_and_refuses_the_rest() {
    let kind = "minecraft:bucket_entity_data";
    let value = read_json(kind, r#""{a:1}""#).unwrap();
    assert_eq!(write_json(kind, &value), r#"{"a":1}"#);
    assert!(read_json(kind, r#""[1,2]""#).is_err());
    assert!(read_json(kind, "1").is_err());
}

#[test]
fn a_wire_boolean_byte_other_than_zero_is_true_and_the_writer_writes_01() {
    let kind = "minecraft:enchantment_glint_override";
    let one = read_hex(kind, "01").unwrap();
    for wire in ["02", "ff"] {
        let value = read_hex(kind, wire).unwrap();
        assert_eq!(value, one, "{wire}");
        assert_eq!(write_hex(kind, &value), "01");
    }
    let kind = "minecraft:written_book_content";
    let resolved = read_hex(kind, "0174000161000002").unwrap();
    assert_eq!(resolved, read_hex(kind, "0174000161000001").unwrap());
    let filtered = read_hex(kind, "01740201740161000000").unwrap();
    assert_eq!(write_hex(kind, &filtered), "01740101740161000000");
}

#[test]
fn the_generation_of_a_written_book_out_of_its_range_is_a_wire_decode_error() {
    let kind = "minecraft:written_book_content";
    assert!(read_hex(kind, "0174000161030000").is_ok());
    for wire in ["0174000161040000", "0174000161ffffffff0f0000"] {
        assert!(read_hex(kind, wire).is_err(), "{wire}");
    }
}

#[test]
fn the_wire_form_of_a_page_above_the_bound_decodes_and_the_saved_writer_keeps_it() {
    let wire = format!("01740001610001087ffe{}0000", "61".repeat(32766));
    let value = read_hex("minecraft:written_book_content", &wire).unwrap();
    assert!(write_json("minecraft:written_book_content", &value).contains(&"a".repeat(32766)));
}
