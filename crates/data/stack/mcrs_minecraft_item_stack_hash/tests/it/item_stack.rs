use mcrs_minecraft_item_stack_fixtures::ItemTemplateExt;
use mcrs_minecraft_nbt::Compare;
use std::sync::LazyLock;

use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::{PatchEntry, UndecodedValue};
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_test_alloc::allocations;

use crate::common::opaque;
use crate::common::with_damage;
use crate::common::without;

static TABLE: LazyLock<[Prototype; 2]> = LazyLock::new(|| {
    [
        Prototype::new(Box::new([opaque(DataComponentType::Damage, &Tag::Int(0))])),
        Prototype::new(Box::new([])),
    ]
});

fn count(count: u8) -> Count {
    Count::new(count).expect("the test counts are not zero")
}

fn stack(kind: u16, items: u8) -> ItemStack {
    ItemStack::new(Kind(kind), count(items))
}

fn damaged(stack: ItemStack, damage: i32, table: &[Prototype]) -> ItemStack {
    stack
        .set_typed(Damage(damage), &NoNames, table)
        .expect("a damage has a saved form")
}

fn undamaged(stack: ItemStack, table: &[Prototype]) -> ItemStack {
    ItemStack::normalize(
        without(stack.into_template(), DataComponentType::Damage),
        table,
    )
}

fn unknown(nbt: &str, table: &[Prototype]) -> ItemStack {
    let entry = PatchEntry::Unknown(UndecodedValue {
        name: ResourceLocationBuf::read("mod:charge").expect("an identifier"),
        bytes: unhex(nbt).into_boxed_slice(),
    });
    ItemStack::normalize(stack(0, 1).into_template().with_entry(entry), table)
}

#[test]
fn stk_eq_001_a_patch_that_restates_the_prototype_has_the_same_components_as_no_patch() {
    let restated = with_damage(ItemTemplate::new(Kind(0), count(1)), 0);
    let restated = ItemStack::normalize(restated, &TABLE[..]);
    assert!(restated.same_components(&stack(0, 1), &mut Compare::default()));
}

#[test]
fn stacks_compare_by_item_then_components_then_count() {
    let table = &TABLE[..];
    let cases: [(&str, ItemStack, ItemStack, [bool; 3]); 10] = [
        (
            "a set of the prototype value",
            damaged(stack(0, 1), 0, table),
            stack(0, 1),
            [true, true, true],
        ),
        (
            "a removal of a type that the prototype does not have",
            undamaged(stack(1, 1), table),
            stack(1, 1),
            [true, true, true],
        ),
        (
            "a removal of a prototype component",
            undamaged(stack(0, 1), table),
            stack(0, 1),
            [true, false, false],
        ),
        (
            "a set back to the prototype value after a change",
            damaged(damaged(stack(0, 1), 3, table), 0, table),
            stack(0, 1),
            [true, true, true],
        ),
        (
            "different values of one type",
            damaged(stack(0, 1), 1, table),
            damaged(stack(0, 1), 2, table),
            [true, false, false],
        ),
        (
            "a value against a removal of one type",
            damaged(stack(1, 1), 0, table),
            undamaged(stack(1, 1), table),
            [true, false, false],
        ),
        (
            "different counts",
            stack(0, 1),
            stack(0, 64),
            [true, true, false],
        ),
        (
            "different items",
            stack(0, 1),
            stack(1, 1),
            [false, false, false],
        ),
        (
            "an unknown component with another order of keys",
            unknown("0a0100016101010001620200", table),
            unknown("0a0100016202010001610100", table),
            [true, true, true],
        ),
        (
            "different values of one unknown component",
            unknown("0a010001610100", table),
            unknown("0a010001610200", table),
            [true, false, false],
        ),
    ];
    for (name, left, right, expected) in cases {
        let compared = [
            left.same_item(&right),
            left.same_components(&right, &mut Compare::default()),
            left == right,
        ];
        assert_eq!(compared, expected, "{name}");
    }
}

#[test]
fn a_copy_of_a_stack_with_an_empty_patch_allocates_nothing() {
    let held = stack(0, 1);
    let before = allocations();
    let copy = held.clone();
    let allocated = allocations() - before;
    assert_eq!(copy, held, "a copy is the same stack");
    assert_eq!(allocated, 0);
}
