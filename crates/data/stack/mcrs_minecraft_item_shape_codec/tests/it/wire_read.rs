use std::collections::BTreeMap;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{
    Equality, Field, FieldDefault, NameLookup, NameTable, NoNames, NodeId, OutOfRange, Root, Shape,
    ShapeError, ShapeTable, Wire, WireRead,
};
use mcrs_minecraft_item_shape_codec::{read_wire, write_wire};
use mcrs_minecraft_item_stack_fixtures::{report_names, same, unhex};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{Decode, Encode};
use mcrs_test_alloc::allocations;
use serde::Deserialize;

use crate::samples::{VALUE_LEVEL, component, fixture};

#[derive(Deserialize)]
struct SampleFile {
    samples: BTreeMap<String, Vec<Sample>>,
}

#[derive(Deserialize)]
struct Sample {
    wire: String,
}

fn read(kind: &str, wire: &[u8]) -> Result<Vec<u8>, ShapeError> {
    let mut value = Vec::new();
    let names = report_names().unwrap();
    read_wire(
        &SHAPES,
        component(kind),
        &mut &wire[..],
        VALUE_LEVEL,
        names,
        &mut value,
    )?;
    Ok(value)
}

fn write(kind: &str, value: &[u8]) -> Result<Vec<u8>, ShapeError> {
    let mut wire = Vec::new();
    write_wire(
        &SHAPES,
        component(kind),
        value,
        report_names().unwrap(),
        &mut wire,
    )?;
    Ok(wire)
}

fn text_root(kind: &str) -> bool {
    SHAPES
        .component_root(component(kind))
        .and_then(|root| SHAPES.node(root))
        .is_some_and(|shape| matches!(shape, Shape::Text))
}

fn typed_text(wire: &[u8]) -> Vec<u8> {
    let text: Text = Text::decode(&mut &wire[..]).expect("the sample is a text");
    let mut written = Vec::new();
    text.encode(&mut written).expect("a text has a wire form");
    written
}

const VALUE_FORM_CHANGES: &[(&str, &str)] = &[
    ("00000100ac02280001010000", "00000100ff01280001010000"),
    ("00000100ffffffff0f280001010000", "0000010000280001010000"),
];

fn same_wire(kind: &str, written: &[u8], expected: &[u8]) -> bool {
    if !saved_nbt(kind) {
        return written == expected;
    }
    let tree = |bytes: &[u8]| NbtTag::decode(&mut &bytes[..]).ok();
    matches!((tree(written), tree(expected)), (Some(left), Some(right)) if same(&left, &right))
}

#[test]
fn the_wire_read_and_the_wire_write_give_the_bytes_of_each_sample() {
    let samples: SampleFile = fixture("item-component-samples.json");
    let mut failures = Vec::new();
    for (kind, samples) in &samples.samples {
        for sample in samples {
            let wire = unhex(&sample.wire).expect("the sample is hex");
            let expected = if text_root(kind) {
                typed_text(&wire)
            } else {
                VALUE_FORM_CHANGES
                    .iter()
                    .find(|(changed, _)| *changed == sample.wire)
                    .map_or_else(|| wire.clone(), |(_, written)| unhex(written).unwrap())
            };
            let written = read(kind, &wire).and_then(|value| write(kind, &value));
            if !written
                .as_ref()
                .is_ok_and(|written| same_wire(kind, written, &expected))
            {
                failures.push(format!("{kind} {}: {written:02x?}", sample.wire));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[derive(Deserialize)]
struct UnknownNames {
    values: Vec<NameCase>,
    decode_errors: Vec<NameCase>,
}

#[derive(Deserialize)]
struct NameCase {
    kind: String,
    wire: String,
}

fn saved_nbt(kind: &str) -> bool {
    SHAPES
        .component_root(component(kind))
        .and_then(|root| SHAPES.node(root))
        .is_some_and(|shape| matches!(shape, Shape::SavedNbt(_)))
}

#[test]
fn a_name_that_no_table_holds_ends_the_wire_read_and_a_known_name_reads_back() {
    let cases: UnknownNames = fixture("item-unknown-names.json");
    let mut failures = Vec::new();
    for case in &cases.values {
        let kind = format!("minecraft:{}", case.kind);
        let wire = unhex(&case.wire).expect("the case is hex");
        let written = read(&kind, &wire).and_then(|value| write(&kind, &value));
        if !written
            .as_ref()
            .is_ok_and(|written| same_wire(&kind, written, &wire))
        {
            failures.push(format!("{kind} {}: {written:02x?}", case.wire));
        }
    }
    for case in &cases.decode_errors {
        let kind = format!("minecraft:{}", case.kind);
        let wire = unhex(&case.wire).expect("the case is hex");
        if let Ok(value) = read(&kind, &wire) {
            failures.push(format!("{kind} {}: Ok({value:02x?})", case.wire));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_value_of_a_tag_is_its_dense_tag_id() {
    let names = report_names().unwrap();
    let planks = ResourceLocation::new("minecraft", "planks").unwrap();
    let id = names.tag_id(NameTable::Item, planks).unwrap();
    let wire = unhex("00106d696e6563726166743a706c616e6b73").unwrap();

    let value = read("minecraft:repairable", &wire).unwrap();

    let mut expected = vec![0];
    let mut id = u32::from(id);
    while id >= 0x80 {
        expected.push(u8::try_from(id & 0x7f).unwrap() | 0x80);
        id >>= 7;
    }
    expected.push(u8::try_from(id).unwrap());
    assert_eq!(value, expected);
}

#[test]
fn a_tag_that_no_table_holds_is_an_unknown_tag() {
    let wire = unhex("00106d6372735f6e6f6e653a706c616e6b73").unwrap();

    assert!(matches!(
        read("minecraft:repairable", &wire),
        Err(ShapeError::UnknownTag { .. })
    ));
}

const INT: Shape = Shape::Int {
    min: i32::MIN,
    max: i32::MAX,
    wire: Wire::Unchecked,
};

const PAIR: [Field; 2] = [
    Field::new("key", NodeId(2), FieldDefault::Absent),
    Field::new("value", NodeId(2), FieldDefault::Absent),
];

const DEFAULTED: [Field; 2] = [
    Field::new("first", NodeId(2), FieldDefault::Absent),
    Field::new("second", NodeId(3), FieldDefault::Field(0)),
];

struct RuleCase {
    rule: &'static str,
    nodes: &'static [Shape],
    wire: &'static str,
    value: &'static str,
    written: &'static str,
}

const RULE_CASES: &[RuleCase] = &[
    RuleCase {
        rule: "a position holds x, y and z as var-ints",
        nodes: &[Shape::Position],
        wire: "0000004000003ffe",
        value: "01feffffff0f03",
        written: "0000004000003ffe",
    },
    RuleCase {
        rule: "a var-int is in its shortest encoding",
        nodes: &[INT],
        wire: "8100",
        value: "01",
        written: "01",
    },
    RuleCase {
        rule: "a clamped byte holds the clamped number",
        nodes: &[Shape::Byte(OutOfRange::Clamp)],
        wire: "ac02",
        value: "ff01",
        written: "ff01",
    },
    RuleCase {
        rule: "a set holds each element one time",
        nodes: &[Shape::Set { item: NodeId(1) }, INT],
        wire: "0401020102",
        value: "020102",
        written: "020102",
    },
    RuleCase {
        rule: "the last slot is not empty",
        nodes: &[Shape::Slots { max: 256 }],
        wire: "03000000",
        value: "00",
        written: "00",
    },
    RuleCase {
        rule: "the records of one key are together",
        nodes: &[
            Shape::Multimap {
                item: NodeId(1),
                key: 0,
                max: 256,
            },
            Shape::Record {
                fields: &PAIR,
                bare: None,
            },
            INT,
        ],
        wire: "03010a020b010c",
        value: "03010a010c020b",
        written: "03010a010c020b",
    },
    RuleCase {
        rule: "an absent field with a default holds the default",
        nodes: &[
            Shape::Record {
                fields: &DEFAULTED,
                bare: None,
            },
            Shape::Unit,
            INT,
            Shape::Optional(NodeId(2)),
        ],
        wire: "0500",
        value: "0505",
        written: "0500",
    },
    RuleCase {
        rule: "a field equal to its default is written as absent",
        nodes: &[
            Shape::Record {
                fields: &DEFAULTED,
                bare: None,
            },
            Shape::Unit,
            INT,
            Shape::Optional(NodeId(2)),
        ],
        wire: "050105",
        value: "0505",
        written: "0500",
    },
];

const HAND_ROOT: [Root; 1] = [Root {
    node: NodeId(0),
    wire: WireRead::Walk,
    equality: Equality::Walk,
}];

#[test]
fn the_wire_read_gives_the_value_form_of_each_rule() {
    let mut failures = Vec::new();
    for case in RULE_CASES {
        let table = ShapeTable::new(case.nodes, &HAND_ROOT, &[], &[]);
        let wire = unhex(case.wire).unwrap();
        let mut value = Vec::new();
        let read = read_wire(
            &table,
            ComponentType(0),
            &mut &wire[..],
            VALUE_LEVEL,
            &NoNames,
            &mut value,
        );
        let mut written = Vec::new();
        let write = read
            .and_then(|()| write_wire(&table, ComponentType(0), &value, &NoNames, &mut written));
        if write.is_err()
            || value != unhex(case.value).unwrap()
            || written != unhex(case.written).unwrap()
        {
            failures.push(format!(
                "{}: {write:?} {value:02x?} {written:02x?}",
                case.rule
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn the_wire_read_into_a_buffer_with_capacity_allocates_nothing() {
    let names = report_names().unwrap();
    let wires = [
        (
            component("minecraft:tool"),
            unhex("01000e6d696e6563726166743a6c6f677300003f8000000101").unwrap(),
        ),
        (
            component("minecraft:entity_data"),
            unhex("670a0100044e6f41490109000454616773080000000100016100").unwrap(),
        ),
    ];
    let mut value = Vec::with_capacity(256);

    let before = allocations();
    for (kind, wire) in &wires {
        read_wire(
            &SHAPES,
            *kind,
            &mut &wire[..],
            VALUE_LEVEL,
            names,
            &mut value,
        )
        .unwrap();
    }

    assert_eq!(allocations() - before, 0);
}

#[test]
fn a_network_nbt_reads_a_negative_zero_float_or_double_as_positive_zero() {
    let cases = [
        ("0a050001618000000000", "0a050001610000000000"),
        (
            "0a06000161800000000000000000",
            "0a06000161000000000000000000",
        ),
        (
            "0a0900016c05000000023f8000008000000000",
            "0a0900016c05000000023f8000000000000000",
        ),
        (
            "0a0a00016305000166800000000000",
            "0a0a00016305000166000000000000",
        ),
        (
            "0a0900016c0a000000010600016480000000000000000000",
            "0a0900016c0a000000010600016400000000000000000000",
        ),
        ("0a030001698000000000", "0a030001698000000000"),
    ];
    for (wire, expected) in cases {
        let value = read("minecraft:custom_data", &unhex(wire).unwrap());
        let expected_value = read("minecraft:custom_data", &unhex(expected).unwrap());
        assert_eq!(value, expected_value, "{wire}");
        let written = value.and_then(|value| write("minecraft:custom_data", &value));
        assert_eq!(written, Ok(unhex(expected).unwrap()), "{wire}");
    }
}
