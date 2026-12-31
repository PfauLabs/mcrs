use std::collections::BTreeMap;

use mcrs_minecraft_nbt_serde::overwrite_network;
use mcrs_test_alloc::allocations;
use serde::Serialize;

use crate::support::{IntArray, encode_into, tag};

#[derive(Serialize)]
enum Mode {
    Survival,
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
    uuid: IntArray,
    nested: Vec<Inner>,
    tuple: (i8, &'static str),
}

fn allocations_of_a_warm_write(value: &impl Serialize) -> usize {
    let mut output = Vec::with_capacity(4096);
    for _ in 0..2 {
        output.clear();
        assert!(encode_into(value, &mut output));
    }
    output.clear();
    let mut lent = Vec::new();
    for _ in 0..2 {
        assert!(overwrite_network(value, &mut lent).is_ok());
    }
    let before = allocations();
    let written = encode_into(value, &mut output);
    let bytes = overwrite_network(value, &mut lent);
    let count = allocations() - before;
    assert!(written, "the value is writable");
    assert_eq!(bytes, Ok(&*output));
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
        uuid: IntArray(vec![1, -2, 3, -4]),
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
    let mixed_list = tag(
        "0a 08 0004 74657874 0001 61 09 0005 6578747261 0a 00000002 \
         08 0000 0001 62 00 08 0004 74657874 0001 63 01 0004 626f6c64 01 00 00",
    );
    let wrappers = tag("09 0a 00000002 03 0000 00000001 00 03 0001 61 00000002 00");
    let arrays = tag(
        "0a 07 0001 62 00000003 0001ff 0b 0001 69 00000001 00000001 \
         0c 0001 6c 00000001 7fffffffffffffff 00",
    );

    let counts = [
        ("a typed struct", allocations_of_a_warm_write(&typed)),
        ("a mixed list", allocations_of_a_warm_write(&mixed_list)),
        (
            "a list with wrappers",
            allocations_of_a_warm_write(&wrappers),
        ),
        ("the array kinds", allocations_of_a_warm_write(&arrays)),
    ];
    for (label, count) in counts {
        assert_eq!(count, 0, "{label} allocated after warm-up");
    }
}
