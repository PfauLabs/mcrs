use std::collections::BTreeMap;

use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::encode_wire_bytes;
use mcrs_minecraft_nbt_serde::nbt_int_array;
use mcrs_test_alloc::allocations;
use serde::Serialize;
use serde::Serializer;

#[derive(Serialize)]
enum Mode {
    Survival,
}

struct Uuid([i32; 4]);

impl Serialize for Uuid {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        nbt_int_array(self.0, serializer)
    }
}

#[derive(Serialize)]
struct Inner {
    name: &'static str,
    values: [i64; 3],
}

#[derive(Serialize)]
struct Typed {
    flag: bool,
    int: u32,
    double: f64,
    skipped: Option<i32>,
    map: BTreeMap<&'static str, i32>,
    mode: Mode,
    uuid: Uuid,
    nested: Vec<Inner>,
    tuple: (i8, &'static str),
}

fn compound(entries: impl IntoIterator<Item = (&'static str, NbtTag)>) -> NbtTag {
    NbtTag::Compound(NbtCompound {
        child_tags: entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    })
}

fn writes_nothing_after_warm_up<T: Serialize>(value: &T) -> usize {
    let mut output = Vec::with_capacity(4096);
    for _ in 0..2 {
        output.clear();
        encode_wire_bytes(value, &mut output).unwrap();
    }
    output.clear();
    let before = allocations();
    let written = encode_wire_bytes(value, &mut output);
    let count = allocations() - before;
    assert!(written.is_ok(), "the value is writable");
    assert!(!output.is_empty(), "the write produced bytes");
    count
}

#[test]
fn a_write_into_a_buffer_with_capacity_allocates_nothing() {
    let typed = Typed {
        flag: true,
        int: 7,
        double: 1.5,
        skipped: None,
        map: BTreeMap::from([("a", 1), ("b", 2)]),
        mode: Mode::Survival,
        uuid: Uuid([1, -2, 3, -4]),
        nested: vec![
            Inner {
                name: "x",
                values: [1, 2, 3],
            },
            Inner {
                name: "y",
                values: [4, 5, 6],
            },
        ],
        tuple: (-1, "t"),
    };
    let styled = compound([
        ("text", NbtTag::String("c".to_owned())),
        ("bold", NbtTag::Byte(1)),
    ]);
    let mixed_list = compound([
        ("text", NbtTag::String("a".to_owned())),
        (
            "extra",
            NbtTag::List(vec![NbtTag::String("b".to_owned()), styled]),
        ),
    ]);
    let wrappers = NbtTag::List(vec![
        compound([("", NbtTag::Int(1))]),
        compound([("a", NbtTag::Int(2))]),
    ]);
    let arrays = compound([
        ("bytes", NbtTag::ByteArray(Box::new([0, 1, 255]))),
        ("ints", NbtTag::IntArray(vec![1, -2, 3, -4])),
        ("longs", NbtTag::LongArray(vec![i64::MAX])),
    ]);

    let counts = [
        ("a typed struct", writes_nothing_after_warm_up(&typed)),
        ("a mixed list", writes_nothing_after_warm_up(&mixed_list)),
        (
            "a list with wrappers",
            writes_nothing_after_warm_up(&wrappers),
        ),
        ("the array kinds", writes_nothing_after_warm_up(&arrays)),
    ];
    for (label, count) in counts {
        assert_eq!(count, 0, "{label} allocated after warm-up");
    }
}
