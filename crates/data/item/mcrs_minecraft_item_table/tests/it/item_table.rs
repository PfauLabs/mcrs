use std::sync::LazyLock;

use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;

const STONE: Kind = Kind(0);
const SWORD: Kind = Kind(1);
const STICK: Kind = Kind(2);

const DEFINITIONS: [(&str, &str); 3] = [
    (
        "minecraft:stone",
        r#"{"minecraft:max_stack_size": 64, "minecraft:repair_cost": 0}"#,
    ),
    (
        "minecraft:sword",
        r#"{"minecraft:max_stack_size": 1, "minecraft:max_damage": 250, "minecraft:damage": 0}"#,
    ),
    ("minecraft:stick", r#"{"minecraft:repair_cost": 7}"#),
];

static TABLE: LazyLock<ItemTable> = LazyLock::new(|| {
    let sources: Vec<String> = DEFINITIONS
        .iter()
        .zip(0_u16..)
        .map(|((identifier, components), id)| {
            format!(
                r#"{{"format_version": "1", "minecraft:item": {{"description": {{"identifier": "{identifier}", "protocol_id": {id}}}, "components": {components}}}}}"#
            )
        })
        .collect();
    let names = report_names().expect("the report names load");
    bake(
        sources.iter().map(|source| DefinitionFile {
            name: "test",
            bytes: source.as_bytes(),
        }),
        names,
    )
    .expect("the definitions bake")
    .table
});

fn stack(kind: Kind) -> ItemStack {
    ItemStack::new(kind, Count::new(1).expect("one is a count"))
}

fn repair_cost() -> ComponentType {
    ComponentType(DataComponentType::RepairCost.id().number())
}

fn repair_cost_of(stack: &ItemStack) -> Option<i32> {
    let view = StackWithTable::new(stack, &*TABLE);
    match ValueView::of(view.value(repair_cost())?) {
        Ok(ValueView::Leaf(Leaf::Int(cost))) => Some(cost),
        other => panic!("a repair cost is an int: {other:?}"),
    }
}

fn held<T: for<'a> Typed<'a>>(stack: &ItemStack) -> Option<T> {
    mcrs_minecraft_item_shape::Holds::get(&StackWithTable::new(stack, &*TABLE))
}

fn damaged(stack: ItemStack, damage: i32) -> ItemStack {
    stack
        .set_typed(Damage(damage), &NoNames, &*TABLE)
        .expect("a damage has a saved form")
}

fn undamaged(stack: ItemStack) -> ItemStack {
    let mut template = stack.into_template();
    template.put_entry(PatchEntry::Removal(Damage::TYPE));
    ItemStack::normalize(template, &*TABLE)
}

#[test]
fn the_effective_value_is_the_patch_entry_or_else_the_prototype() {
    let cases: [(&str, ItemStack, Option<Damage>); 5] = [
        ("no patch", stack(SWORD), Some(Damage(0))),
        ("an override", damaged(stack(SWORD), 12), Some(Damage(12))),
        ("a removal", undamaged(stack(SWORD)), None),
        ("a type the prototype lacks", stack(STICK), None),
        (
            "a value the prototype lacks",
            damaged(stack(STICK), 3),
            Some(Damage(3)),
        ),
    ];
    for (name, stack, expected) in cases {
        assert_eq!(held::<Damage>(&stack), expected, "{name}");
    }
    assert_eq!(
        repair_cost_of(&stack(SWORD)),
        None,
        "a neutral type the prototype lacks"
    );
}

#[test]
fn an_entry_of_another_type_leaves_the_prototype_value() {
    let mut template = damaged(stack(STONE), 4).into_template();
    template.put_entry(PatchEntry::Removal(repair_cost()));
    let stack = ItemStack::normalize(template, &*TABLE);
    assert_eq!(held::<MaxStackSize>(&stack), Some(MaxStackSize(64)));
}

#[test]
fn a_kind_out_of_range_has_no_prototype_and_no_effective_value() {
    let kind = Kind(3);
    assert!(TABLE.prototype(kind).is_none(), "the table has three kinds");
    assert_eq!(held::<MaxStackSize>(&stack(kind)), None);
}

#[test]
fn a_prototype_value_is_neutral_only_when_it_equals_the_neutral_value() {
    let cases: [(Kind, bool); 3] = [(STONE, true), (SWORD, false), (STICK, false)];
    for (kind, expected) in cases {
        assert!(TABLE.prototype(kind).is_some(), "the kind is in the table");
        assert_eq!(
            repair_cost_of(&stack(kind)) == Some(0),
            expected,
            "{kind:?}"
        );
    }
}
