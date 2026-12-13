use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack_fixtures::IndexedNames;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_wire::Decode;
use mcrs_test_alloc::allocations;

use crate::common::stack;
use mcrs_minecraft_fixtures::unhex;

const STONE: u16 = 1;

#[test]
fn a_new_count_replaces_only_the_count_of_a_frame() {
    let one = Count::new(5).expect("five is a count");
    for (before, after) in [
        ("07 01 00 00", "05 01 00 00"),
        ("ff01 01 00 00", "05 01 00 00"),
        ("8002 01 00 01 01", "05 01 00 01 01"),
        (
            "8002 01 00 14 0102030405060708090a0b0c0d0e0f1011121314",
            "05 01 00 14 0102030405060708090a0b0c0d0e0f1011121314",
        ),
    ] {
        let mut frame = WireStack::decode(&mut unhex(before).as_slice()).expect("a frame");
        assert_eq!(frame.set_count(one), Ok(()), "{before}");
        assert_eq!(frame.bytes(), unhex(after), "{before}");
        assert_eq!(frame.count(), 5, "{before}");
    }
    let mut empty = WireStack::EMPTY;
    assert_eq!(empty.set_count(one), Err(WireError::EmptyStack));
    assert_eq!(empty, WireStack::EMPTY);
}

#[test]
fn a_plain_stack_writes_into_a_warm_buffer_without_an_allocation() {
    let mut scratch = Vec::new();
    let mut write = || {
        let before = allocations();
        let written = WireStack::write_into(Some(&stack(STONE, 7)), &IndexedNames, &mut scratch);
        (written, allocations() - before)
    };
    let _ = write();
    let (written, allocated) = write();
    assert_eq!(allocated, 0);
    assert_eq!(
        written,
        WireStack::write(Some(&stack(STONE, 7)), &IndexedNames)
    );
}
