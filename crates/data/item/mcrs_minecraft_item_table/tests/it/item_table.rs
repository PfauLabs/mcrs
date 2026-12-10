use std::sync::LazyLock;

use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::MaxStackSize;
use mcrs_minecraft_item_component::Neutral;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::Rarity;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_stack::StackView;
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
        r#"{"minecraft:max_stack_size": 64, "minecraft:rarity": "common"}"#,
    ),
    (
        "minecraft:sword",
        r#"{"minecraft:max_stack_size": 1, "minecraft:max_damage": 250, "minecraft:damage": 0}"#,
    ),
    ("minecraft:stick", r#"{"minecraft:rarity": "rare"}"#),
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

fn get<T: ItemComponent + Clone>(stack: &ItemStack) -> Option<T> {
    StackWithTable::new(stack, &*TABLE).get::<T>().cloned()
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
    template.put_entry(PatchEntry::UndecodedRemoval(Damage::TYPE));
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
        get::<RepairCost>(&stack(STICK)),
        None,
        "a neutral type the prototype lacks"
    );
}

#[test]
fn an_entry_of_another_type_leaves_the_prototype_value() {
    let stack = damaged(stack(STONE), 4).unset::<Rarity>(&*TABLE);
    assert_eq!(get::<MaxStackSize>(&stack), Some(MaxStackSize(64)));
}

#[test]
fn a_kind_out_of_range_has_no_prototype_and_no_effective_value() {
    let kind = Kind(3);
    assert!(TABLE.prototype(kind).is_none(), "the table has three kinds");
    assert_eq!(get::<MaxStackSize>(&stack(kind)), None);
}

#[test]
fn a_prototype_value_is_neutral_only_when_it_equals_the_neutral_value() {
    let cases: [(Kind, bool); 3] = [(STONE, true), (SWORD, false), (STICK, false)];
    for (kind, expected) in cases {
        let prototype = TABLE.prototype(kind).expect("the kind is in the table");
        assert_eq!(
            prototype.get::<Rarity>() == Some(Rarity::NEUTRAL),
            expected,
            "{kind:?}"
        );
    }
}
