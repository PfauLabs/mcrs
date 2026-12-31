use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::{
    Equality, Field, FieldDefault, FloatRange, NbtForm, NodeId, Root, Shape, ShapeTable, Single,
    ValueRef, ValueView, Wire, WireRead,
};
use mcrs_minecraft_nbt::Compare;

const INT: Shape = Shape::Int {
    min: i32::MIN,
    max: i32::MAX,
    wire: Wire::Unchecked,
};

const PAIR: [Field; 2] = [
    Field::new("key", NodeId(2), FieldDefault::Absent),
    Field::new("value", NodeId(2), FieldDefault::Absent),
];

const ROOT: [Root; 1] = [Root {
    node: NodeId(0),
    wire: WireRead::Walk,
    equality: Equality::Walk,
}];

const SET: &[Shape] = &[Shape::Set { item: NodeId(1) }, INT];
const LIST: &[Shape] = &[
    Shape::List {
        item: NodeId(1),
        min: 0,
        max: 256,
        single: Single::List,
    },
    INT,
];
const MAP: &[Shape] = &[
    Shape::Map {
        key: NodeId(1),
        value: NodeId(1),
    },
    INT,
];
const MULTIMAP: &[Shape] = &[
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
];
const FLOAT: &[Shape] = &[Shape::Float(FloatRange::Any)];
const DOUBLE: &[Shape] = &[Shape::Double];
const NBT: &[Shape] = &[Shape::Nbt(NbtForm::Network)];

#[test]
fn two_values_are_equal_by_the_equality_of_their_shape() {
    let cases: [(&str, &[Shape], &str, &str, bool); 13] = [
        ("set order", SET, "020102", "020201", true),
        ("set elements", SET, "020102", "020103", false),
        ("list order", LIST, "020102", "020201", false),
        ("map key order", MAP, "02010a020b", "02020b010a", true),
        ("map value", MAP, "02010a020b", "02010a020c", false),
        (
            "multimap key order",
            MULTIMAP,
            "03010a010c020b",
            "03020b010a010c",
            true,
        ),
        (
            "multimap order in a key",
            MULTIMAP,
            "03010a010c020b",
            "03010c010a020b",
            false,
        ),
        ("two NaN", FLOAT, "7fc00000", "7fc00001", true),
        (
            "two double NaN",
            DOUBLE,
            "7ff8000000000000",
            "fff8000000001234",
            true,
        ),
        (
            "zero and negative zero",
            FLOAT,
            "00000000",
            "80000000",
            false,
        ),
        (
            "nbt number kinds",
            NBT,
            "0a010001610100",
            "0a030001610000000100",
            false,
        ),
        (
            "nbt key order",
            NBT,
            "0a0100016101010001620200",
            "0a0100016202010001610100",
            true,
        ),
        (
            "nbt repeated key",
            NBT,
            "0a0100016101010001610200",
            "0a010001610200",
            true,
        ),
    ];
    let mut compare = Compare::default();
    let mut failures = Vec::new();
    for (rule, nodes, left, right, equal) in cases {
        let table = ShapeTable::new(nodes, &ROOT, &[], &[]);
        let left = unhex(left);
        let right = unhex(right);
        let value = |bytes| ValueRef::new(&table, ComponentType(0), bytes).unwrap();
        if ValueView::same(value(&left), value(&right), &mut compare) != equal {
            failures.push(rule);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
