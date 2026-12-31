use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::shapes::{ITEM_PREDICATE_ROOT, MOB_EFFECTS_PREDICATE_ROOT, SHAPES};
use mcrs_minecraft_item_shape_codec::{
    ComponentPatchFile, Saved, SavedSeed, read_wire, write_wire,
};
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_nbt::Budget;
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
        &mut Budget::default(),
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

enum Place {
    Component(&'static str),
    Root(RootId),
    Patch,
}

fn read_place(place: &Place, json: &str) -> Result<String, String> {
    match place {
        Place::Component(kind) => read_json(kind, json).map(|value| write_json(kind, &value)),
        Place::Root(root) => {
            let names = report_names().unwrap();
            let mut value = Vec::new();
            SavedSeed::at_root(SHAPES, *root, names, &mut value)
                .expect("the root exists")
                .deserialize(&mut serde_json::Deserializer::from_str(json))
                .map_err(|error| error.to_string())?;
            let saved = Saved::at_root(SHAPES, *root, &value, names).expect("the root exists");
            serde_json::to_string(&saved).map_err(|error| error.to_string())
        }
        Place::Patch => serde_json::from_str::<ComponentPatchFile>(json)
            .map(|_| json.to_owned())
            .map_err(|error| error.to_string()),
    }
}

#[test]
fn a_json_number_of_an_int_place_is_whole_and_in_the_range_of_the_place() {
    let map_id = || Place::Component("minecraft:map_id");
    let loot = || Place::Component("minecraft:container_loot");
    let colour = || Place::Component("minecraft:dyed_color");
    let fireworks = || Place::Component("minecraft:fireworks");
    let explosion = || Place::Component("minecraft:firework_explosion");
    let potion = || Place::Component("minecraft:potion_contents");
    let stew = || Place::Component("minecraft:suspicious_stew_effects");
    let effects = || Place::Root(MOB_EFFECTS_PREDICATE_ROOT);
    let same =
        |place, json: &str, written: &str| (place, json.to_owned(), Some(written.to_owned()));
    let fault = |place, json: &str| (place, json.to_owned(), None);
    let cases = [
        same(map_id(), "1", "1"),
        same(map_id(), "1.0", "1"),
        same(map_id(), "1e0", "1"),
        same(map_id(), "-0.0", "0"),
        same(map_id(), "-2147483648", "-2147483648"),
        fault(map_id(), "1.5"),
        fault(map_id(), "-1.5"),
        fault(map_id(), "2147483648"),
        fault(map_id(), "4294967297"),
        fault(map_id(), "1e30"),
        same(
            loot(),
            &seed("9223372036854775807"),
            &seed("9223372036854775807"),
        ),
        same(loot(), &seed("1.0e18"), &seed("1000000000000000000")),
        fault(loot(), &seed("9223372036854775808")),
        fault(loot(), &seed("18446744073709551617")),
        fault(loot(), &seed("1e19")),
        fault(loot(), &seed("1.5")),
        same(colour(), "4294901760", "-65536"),
        same(colour(), "-2147483648", "-2147483648"),
        fault(colour(), "4294967296"),
        fault(colour(), "1.5"),
        same(
            potion(),
            r#"{"custom_color":4294901760}"#,
            r#"{"custom_color":-65536}"#,
        ),
        same(
            potion(),
            r#"{"custom_color":-2147483648}"#,
            r#"{"custom_color":-2147483648}"#,
        ),
        fault(potion(), r#"{"custom_color":4294967296}"#),
        fault(potion(), r#"{"custom_color":1.5}"#),
        fault(potion(), r#"{"custom_color":[1.0,0.0,0.0]}"#),
        same(
            explosion(),
            r#"{"shape":"star","colors":[4294901760],"fade_colors":[4294967295]}"#,
            r#"{"shape":"star","colors":[-65536],"fade_colors":[-1]}"#,
        ),
        fault(explosion(), r#"{"shape":"star","colors":[4294967296]}"#),
        fault(
            explosion(),
            r#"{"shape":"star","fade_colors":[-2147483649]}"#,
        ),
        fault(explosion(), r#"{"shape":"star","colors":[[1.0,0.0,0.0]]}"#),
        same(
            fireworks(),
            r#"{"flight_duration":-1}"#,
            r#"{"flight_duration":-1}"#,
        ),
        fault(fireworks(), r#"{"flight_duration":1.5}"#),
        same(
            stew(),
            r#"[{"id":"minecraft:speed","duration":1.5}]"#,
            r#"[{"id":"minecraft:speed"}]"#,
        ),
        fault(
            Place::Component("minecraft:consumable"),
            r#"{"on_consume_effects":[{"effects":[{"id":"minecraft:speed","duration":1.5}],"type":"minecraft:apply_effects"}]}"#,
        ),
        fault(
            Place::Root(ITEM_PREDICATE_ROOT),
            r#"{"count":{"min":1.5,"max":4294967297}}"#,
        ),
        fault(effects(), r#"{"minecraft:speed":{"amplifier":1.5}}"#),
        fault(Place::Patch, r#"{"minecraft:damage":1.5}"#),
        fault(Place::Patch, r#"{"minecraft:damage":4294967297}"#),
        same(
            Place::Patch,
            r#"{"minecraft:damage":1.0,"!minecraft:lore":{}}"#,
            r#"{"minecraft:damage":1.0,"!minecraft:lore":{}}"#,
        ),
    ];
    let mut failures = Vec::new();
    for (place, input, expected) in cases {
        let written = read_place(&place, &input);
        if written.as_ref().ok() != expected.as_ref() {
            failures.push(format!("{input}: {written:?} != {expected:?}"));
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
