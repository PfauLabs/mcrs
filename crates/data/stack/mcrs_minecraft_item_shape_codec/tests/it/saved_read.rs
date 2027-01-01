use mcrs_minecraft_nbt::Budget;
use std::collections::BTreeMap;

use mcrs_minecraft_data_value::free_nbt;
use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_item_shape::shapes::{
    BLOCK_PREDICATE_ROOT, ENTITY_COMPONENTS_ROOT, ENTITY_PREDICATES_ROOT, ITEM_PREDICATE_ROOT,
    MOB_EFFECTS_PREDICATE_ROOT, SHAPES,
};
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_item_shape_codec::{read_wire, write_wire};
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::to_nbt_tag;
use mcrs_minecraft_wire::{Decode, Encode};
use mcrs_test_alloc::process_totals;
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
    let bytes = unhex(nbt);
    let tag = Tag::decode(&mut &bytes[..]).expect("the sample is network NBT");
    saved_read(kind, TagDeserializer(tag.view()))
}

fn wire_read(kind: &str, wire: &str) -> Vec<u8> {
    wire_read_bytes(kind, &unhex(wire)).expect("the wire read takes each sample")
}

fn wire_read_bytes(kind: &str, wire: &[u8]) -> Result<Vec<u8>, ShapeError> {
    let mut value = Vec::new();
    read_wire(
        &SHAPES,
        component(kind),
        &mut &wire[..],
        VALUE_LEVEL,
        report_names().unwrap(),
        &mut value,
        &mut Budget::default(),
    )?;
    Ok(value)
}

fn saved_tree(kind: &str, value: &[u8]) -> Option<Tag> {
    let saved = Saved::new(SHAPES, component(kind), value, report_names().unwrap())?;
    to_nbt_tag(&saved).ok()
}

fn same_value(kind: &str, value: &[u8], expected: &[u8]) -> bool {
    value == expected
        || saved_tree(kind, value)
            .zip(saved_tree(kind, expected))
            .is_some_and(|(left, right)| left == right)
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
fn equivalent_inputs_read_to_one_value() {
    let apply = r#"{"effects":[{"id":"minecraft:speed","duration":20}],"probability":0.5,"type":"minecraft:apply_effects"}"#;
    let apply_tag_first = r#"{"type":"minecraft:apply_effects","probability":0.5,"effects":[{"id":"minecraft:speed","duration":20}]}"#;
    let remove =
        r#"{"effects":["minecraft:speed","minecraft:poison"],"type":"minecraft:remove_effects"}"#;
    let remove_tag_first =
        r#"{"type":"minecraft:remove_effects","effects":["minecraft:speed","minecraft:poison"]}"#;
    let consumable = |effects: &str| format!(r#"{{"on_consume_effects":[{effects}]}}"#);
    let slot = |item: &str| format!(r#"{{"slot":0,"item":"minecraft:{item}"}}"#);
    let sign = |filtered: &str| format!(r#"{{"messages":["a","b","c","d"]{filtered}}}"#);
    let cases = [
        (
            "minecraft:sign_text_front",
            sign(r#","filtered_messages":["x"]"#),
            sign(""),
        ),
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
    assert!(nested(r#""minecraft:lore":["a"],"lore":["b"]"#).is_err());
    assert!(nested(r#""!minecraft:lore":{},"!lore":{}"#).is_err());
}

#[test]
fn a_repeated_json_key_of_a_nested_patch_keeps_its_last_value() {
    let nested = |components: &str| {
        from_json(
            "minecraft:use_remainder",
            &format!(r#"{{"id":"minecraft:stone","components":{{{components}}}}}"#),
        )
        .expect("use_remainder has a saved seed")
        .expect("the patch reads")
    };
    assert_eq!(
        nested(r#""minecraft:lore":["a"],"minecraft:max_damage":3,"minecraft:lore":["b"]"#),
        nested(r#""minecraft:lore":["b"],"minecraft:max_damage":3"#),
        "STK-SHP-082"
    );
    assert_eq!(
        nested(r#""!minecraft:lore":{},"!minecraft:lore":{}"#),
        nested(r#""!minecraft:lore":{}"#),
        "STK-SHP-082"
    );
}

fn root_read<'de, D: Deserializer<'de>>(root: RootId, saved: D) -> Option<Vec<u8>> {
    let mut value = Vec::new();
    let seed = SavedSeed::at_root(SHAPES, root, report_names().unwrap(), &mut value)?;
    seed.deserialize(saved).ok().map(|()| value)
}

#[test]
fn stk_shp_065_a_root_reads_the_same_value_from_json_and_from_its_nbt_tag() {
    let cases = [
        (
            ITEM_PREDICATE_ROOT,
            r##"{"items": "#minecraft:swords", "count": {"min": 1, "max": 3}}"##,
            true,
        ),
        (
            ITEM_PREDICATE_ROOT,
            r#"{"predicates": {"minecraft:attribute_modifiers": {"modifiers": {"contains": [{"amount": {"min": 0.5}}]}}}}"#,
            true,
        ),
        (
            ITEM_PREDICATE_ROOT,
            r#"{"items": "minecraft:no_such_item"}"#,
            false,
        ),
        (
            BLOCK_PREDICATE_ROOT,
            r#"{"blocks": "minecraft:wheat", "state": {"age": {"min": "1", "max": "3"}}, "nbt": "{a: 1b}"}"#,
            true,
        ),
        (
            BLOCK_PREDICATE_ROOT,
            r#"[{"blocks": "minecraft:stone"}]"#,
            false,
        ),
        (BLOCK_PREDICATE_ROOT, r#"{"nbt": {"a": 1}}"#, true),
        (
            ITEM_PREDICATE_ROOT,
            r#"{"predicates": {"minecraft:custom_data": {}}}"#,
            true,
        ),
        (
            MOB_EFFECTS_PREDICATE_ROOT,
            r#"{"minecraft:speed": {"amplifier": {"min": 1}, "ambient": true}}"#,
            true,
        ),
        (
            ENTITY_PREDICATES_ROOT,
            r#"{"minecraft:damage": {"damage": {"min": 1}}}"#,
            true,
        ),
        (ENTITY_COMPONENTS_ROOT, r#"{"minecraft:damage": 3}"#, true),
        (ENTITY_COMPONENTS_ROOT, r#"{"zzz:no_such_type": 3}"#, false),
        (
            ENTITY_COMPONENTS_ROOT,
            r#"{"minecraft:additional_trade_cost": 1}"#,
            false,
        ),
        (
            ITEM_PREDICATE_ROOT,
            r#"{"components": {"minecraft:creative_slot_lock": {}}}"#,
            false,
        ),
    ];
    assert_accepted(&cases);
}

fn assert_accepted(cases: &[(RootId, impl AsRef<str>, bool)]) {
    for (root, json, accepted) in cases {
        let json = json.as_ref();
        let from_json = root_read(*root, &mut serde_json::Deserializer::from_str(json));
        let tag: Tag = free_nbt(&mut serde_json::Deserializer::from_str(json)).expect(json);
        let from_tag = root_read(*root, TagDeserializer(tag.view()));
        assert_eq!(from_json.is_some(), *accepted, "{json}");
        assert_eq!(from_tag, from_json, "{json}");
    }
}

fn show_dialog(dialog: &str) -> String {
    format!(r#""click_event": {{"action": "show_dialog", "dialog": {dialog}}}"#)
}

fn inline_dialogs() -> [(String, bool); 15] {
    let notice =
        |fields: &str| show_dialog(&format!(r#"{{"type": "notice", "title": "y"{fields}}}"#));
    let list = |dialogs: &str| {
        show_dialog(&format!(
            r#"{{"type": "dialog_list", "title": "y", "dialogs": {dialogs}}}"#
        ))
    };
    let item_body =
        |item: &str| notice(&format!(r#", "body": {{"type": "item", "item": {item}}}"#));
    let width = |width: &str| {
        notice(&format!(
            r#", "body": {{"type": "plain_message", "contents": "y", "width": {width}}}"#
        ))
    };
    let unknown_click = r#"{"type": "notice", "title": {"text": "y", "click_event": {"action": "show_dialog", "dialog": "minecraft:no_such_dialog"}}}"#;
    [
        (list(&format!("[{unknown_click}]")), false),
        (list(r#"["minecraft:no_such_dialog"]"#), false),
        (list(r##""#minecraft:no_such_tag""##), false),
        (
            notice(
                r#", "external_title": {"text": "y", "hover_event": {"action": "show_item", "id": "minecraft:no_such_item"}}"#,
            ),
            false,
        ),
        (item_body(r#""minecraft:no_such_item""#), false),
        (item_body(r#"{"id": "minecraft:air"}"#), false),
        (
            item_body(
                r#"{"id": "minecraft:stone", "components": {"minecraft:no_such_component": {}}}"#,
            ),
            false,
        ),
        (item_body(r#""minecraft:stone""#), true),
        (notice(r#", "unknown": 1, "body": [], "inputs": []"#), true),
        (list("[]"), true),
        (
            list(r#"["minecraft:quick_actions", {"type": "notice", "title": "y"}]"#),
            true,
        ),
        (width("4294967496"), true),
        (width("4294967296"), false),
        (width("1.5"), true),
        (width("0.5"), false),
    ]
}

const NESTED_EVENTS: usize = 16;

#[derive(Clone, Copy)]
enum Nesting {
    HoverItem,
    ClickDialog,
    BodyItem,
}

fn nested_events(steps: &[Nesting], levels: usize, payload: &str) -> String {
    let mut text = format!(r#"{{text:"{payload}"}}"#);
    for step in steps.iter().cycle().take(levels) {
        let event = match step {
            Nesting::HoverItem => format!(
                r#"hover_event:{{action:"show_item",id:"stone",components:{{custom_name:{text}}}}}"#
            ),
            Nesting::ClickDialog => format!(
                r#"click_event:{{action:"show_dialog",dialog:{{type:"notice",title:{text}}}}}"#
            ),
            Nesting::BodyItem => format!(
                r#"click_event:{{action:"show_dialog",dialog:{{type:"notice",title:"y",body:{{type:"item",item:{{id:"stone",components:{{custom_name:{text}}}}}}}}}}}"#
            ),
        };
        text = format!(r#"{{text:"x",{event}}}"#);
    }
    text
}

fn listed_dialogs(levels: usize, payload: &str) -> String {
    let mut dialog = format!(r#"{{type:"notice",title:"{payload}"}}"#);
    for _ in 1..levels {
        dialog = format!(r#"{{type:"dialog_list",title:"y",dialogs:{dialog}}}"#);
    }
    format!(r#"{{text:"x",click_event:{{action:"show_dialog",dialog:{dialog}}}}}"#)
}

type Chain = fn(usize, &str) -> String;

const CHAINS: [Chain; 5] = [
    |levels, payload| nested_events(&[Nesting::HoverItem], levels, payload),
    |levels, payload| nested_events(&[Nesting::ClickDialog], levels, payload),
    |levels, payload| nested_events(&[Nesting::BodyItem], levels, payload),
    listed_dialogs,
    |levels, payload| {
        use Nesting::{BodyItem, ClickDialog, HoverItem};
        nested_events(&[HoverItem, ClickDialog, BodyItem], levels, payload)
    },
];

fn network_nbt(text: &str) -> Vec<u8> {
    let mut wire = Vec::new();
    mcrs_minecraft_snbt::parse_tag(text)
        .unwrap()
        .encode(&mut wire)
        .unwrap();
    wire
}

#[test]
fn dlg_dev_009_a_text_reads_with_sixteen_nested_events_and_no_more() {
    for (chain, nested) in CHAINS.iter().enumerate() {
        for (levels, accepted) in [(NESTED_EVENTS, true), (NESTED_EVENTS + 1, false)] {
            let text = nested(levels, "a");
            let tag = mcrs_minecraft_snbt::parse_tag(&text).expect(&text);
            let saved = saved_read("minecraft:custom_name", TagDeserializer(tag.view())).unwrap();
            assert_eq!(saved.is_ok(), accepted, "saved, chain {chain}, {levels}");
            let wire = wire_read_bytes("minecraft:custom_name", &network_nbt(&text));
            assert_eq!(wire.is_ok(), accepted, "wire, chain {chain}, {levels}");
        }
    }
}

fn allocated_by_wire_read(text: &str) -> u64 {
    let wire = network_nbt(text);
    report_names().unwrap();
    let before = process_totals().bytes;
    wire_read_bytes("minecraft:custom_name", &wire).unwrap();
    process_totals().bytes - before
}

#[test]
fn a_wire_read_of_sixteen_nested_events_allocates_at_most_sixteen_times_one() {
    let payload = "a".repeat(65_535);
    for nested in CHAINS {
        let one = allocated_by_wire_read(&nested(1, &payload));
        let many = allocated_by_wire_read(&nested(NESTED_EVENTS, &payload));
        println!("{one} {many}");
        assert!(many <= 16 * one + one / 2, "{one} {many}");
    }
}

#[test]
fn txt_hov_001_a_text_of_a_stack_reads_only_with_events_that_a_client_reads() {
    let hovers = [
        (
            r#"{"action": "show_item", "id": "minecraft:stone", "count": 2, "components": {"minecraft:custom_name": "y"}}"#,
            true,
        ),
        (
            r#"{"action": "show_item", "id": "minecraft:no_such_item"}"#,
            false,
        ),
        (
            r#"{"action": "show_item", "id": "minecraft:air"}"#,
            false,
        ),
        (
            r#"{"action": "show_item", "id": "minecraft:stone", "count": 100}"#,
            false,
        ),
        (
            r#"{"action": "show_item", "id": "minecraft:stone", "components": {"minecraft:no_such_component": {}}}"#,
            false,
        ),
        (
            r##"{"action": "show_item", "id": "minecraft:stone", "components": {"#": 0}}"##,
            false,
        ),
        (
            r#"{"action": "show_entity", "id": "minecraft:pig", "uuid": [1, 2, 3, 4]}"#,
            true,
        ),
        (
            r#"{"action": "show_entity", "id": "minecraft:no_such_entity", "uuid": [1, 2, 3, 4]}"#,
            false,
        ),
        (
            r#"{"action": "show_text", "value": {"text": "y", "hover_event": {"action": "show_item", "id": "minecraft:no_such_item"}}}"#,
            false,
        ),
        (
            r#"{"action": "show_item", "id": "minecraft:stone", "components": {"minecraft:lore": [{"text": "y", "extra": [{"text": "z", "hover_event": {"action": "show_item", "id": "minecraft:no_such_item"}}]}]}}"#,
            false,
        ),
    ]
    .map(|(hover, accepted)| (format!(r#""hover_event": {hover}"#), accepted));
    let clicks = [
        (show_dialog(r#""minecraft:quick_actions""#), true),
        (show_dialog(r#""minecraft:no_such_dialog""#), false),
        (
            show_dialog(r#"{"type": "minecraft:notice", "title": "y"}"#),
            true,
        ),
        (
            format!(
                r#""hover_event": {{"action": "show_text", "value": {{"text": "y", {}}}}}"#,
                show_dialog(r#""minecraft:no_such_dialog""#)
            ),
            false,
        ),
    ];
    let cases: Vec<_> = hovers
        .into_iter()
        .chain(clicks)
        .chain(inline_dialogs())
        .map(|(event, accepted)| {
            let name = format!(r#"{{"minecraft:custom_name": {{"text": "x", {event}}}}}"#);
            (ENTITY_COMPONENTS_ROOT, name, accepted)
        })
        .collect();
    assert_accepted(&cases);
}

fn page_read<L: NameIds>(names: &L, page: &str) -> Option<Vec<u8>> {
    let json = format!(r#"{{"title":"t","author":"a","pages":[{page}]}}"#);
    let mut value = Vec::new();
    let seed = SavedSeed::new(
        SHAPES,
        component("minecraft:written_book_content"),
        names,
        &mut value,
    )?;
    seed.deserialize(&mut serde_json::Deserializer::from_str(&json))
        .ok()
        .map(|()| value)
}

#[test]
fn stk_shp_072_a_written_page_reads_a_bare_text_as_its_raw_value() {
    let hover = r#"{"text":"a","hover_event":{"action":"show_text","value":"b"}}"#;
    let cases = [
        (r#""a""#.to_owned(), r#"{"raw":"a"}"#.to_owned()),
        (hover.to_owned(), format!(r#"{{"raw":{hover}}}"#)),
        (r#"["a","b"]"#.to_owned(), r#"{"raw":["a","b"]}"#.to_owned()),
    ];
    for (bare, map) in cases {
        let named = page_read(report_names().unwrap(), &bare);
        assert!(named.is_some(), "{bare}");
        assert_eq!(named, page_read(report_names().unwrap(), &map), "{bare}");
        assert_eq!(page_read(&NoNames, &bare), named, "{bare}");
        assert_eq!(page_read(&NoNames, &map), named, "{map}");
    }
}

#[test]
fn stk_shp_075_the_saved_reader_refuses_a_string_above_65535_bytes_of_the_wire_form() {
    let predicate = r#"{"predicates":{"minecraft:custom_data":{"a":""#;
    let cases = [
        (
            "minecraft:custom_name",
            r#"{"text":""#,
            r#""}"#,
            "x",
            65_535,
        ),
        (
            "minecraft:custom_name",
            r#"{"text":""#,
            r#""}"#,
            "\u{30a2}",
            21_845,
        ),
        ("minecraft:custom_data", r#"{"a":""#, r#""}"#, "x", 65_535),
        ("minecraft:can_break", predicate, r#""}}}"#, "x", 65_529),
        (
            "minecraft:can_break",
            predicate,
            r#"","b":""}}}"#,
            "x",
            65_524,
        ),
        ("minecraft:lock", predicate, r#""}}}"#, "x", 65_529),
    ];
    for (kind, before, after, unit, longest) in cases {
        for (count, fits) in [(longest, true), (longest + 1, false)] {
            let json = format!("{before}{}{after}", unit.repeat(count));
            let read = from_json(kind, &json).expect("the component has a shape");
            assert_eq!(
                read.is_ok(),
                fits,
                "{kind} from JSON with {count} of {unit}"
            );
            let tag: Tag = serde_json::from_str(&json).unwrap();
            let read = saved_read(kind, TagDeserializer(tag.view())).unwrap();
            assert_eq!(read.is_ok(), fits, "{kind} from NBT with {count} of {unit}");
        }
    }
}

const PADDING_STRINGS: usize = 1100;

fn padding(length: usize) -> String {
    let each = length.div_ceil(PADDING_STRINGS);
    let strings: Vec<String> = (0..PADDING_STRINGS)
        .map(|index| "x".repeat(each.min(length - (index * each).min(length))))
        .collect();
    serde_json::to_string(&strings).unwrap()
}

#[test]
fn stk_shp_076_each_network_nbt_of_a_component_has_a_quota_of_2097152() {
    let cases: [(&str, &str, &str, usize); 4] = [
        ("minecraft:custom_data", r#"{"a":"#, "}", 1_026_501),
        (
            "minecraft:custom_name",
            r#"{"text":"","extra":"#,
            "}",
            1_026_443,
        ),
        (
            "minecraft:lock",
            r#"{"components":{"minecraft:custom_data":{"a":"#,
            "}}}",
            1_026_358,
        ),
        (
            "minecraft:can_break",
            r#"{"predicates":{"minecraft:writable_book_content":{"pages":{"contains":"#,
            "}}}}",
            1_026_433,
        ),
    ];
    for (kind, before, after, longest) in cases {
        for (length, fits) in [(longest, true), (longest + 1, false)] {
            let json = format!("{before}{}{after}", padding(length));
            let tag: Tag = serde_json::from_str(&json).unwrap();
            let read = from_json(kind, &json).expect("the component has a shape");
            assert_eq!(
                read.is_ok(),
                fits,
                "{kind} from JSON at {length}: {:?}",
                read.err()
            );
            let read = saved_read(kind, TagDeserializer(tag.view())).unwrap();
            assert_eq!(
                read.is_ok(),
                fits,
                "{kind} from NBT at {length}: {:?}",
                read.err()
            );
            if kind == "minecraft:can_break" {
                continue;
            }
            let mut wire = Vec::new();
            tag.encode(&mut wire).unwrap();
            let refused = |result: Result<(), ShapeError>| match result {
                Ok(()) => false,
                Err(ShapeError::QuotaExceeded) => true,
                Err(error) => panic!("{kind} at {length}: {error:?}"),
            };
            let read = wire_read_bytes(kind, &wire).map(drop);
            assert_eq!(refused(read), !fits, "{kind} from the wire at {length}");

            let mut value = Vec::new();
            let names = report_names().unwrap();
            SavedSeed::new(SHAPES, component(kind), names, &mut value)
                .unwrap()
                .write(&tag)
                .unwrap();
            let written = write_wire(&SHAPES, component(kind), &value, names, &mut Vec::new());
            assert_eq!(refused(written), !fits, "{kind} to the wire at {length}");
        }
    }
}
