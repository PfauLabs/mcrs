use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack_fixtures::enchanted;
use mcrs_minecraft_registry_fixtures::{SWORD_TABLE, sword};
use mcrs_test_alloc::allocations;

use crate::item_predicate::{bake, enchantment};

#[test]
fn an_item_match_allocates_nothing() {
    let predicate = bake(
        r##"{
            "items": "#minecraft:swords",
            "count": {"max": 1},
            "components": {"minecraft:damage": 100},
            "predicates": {
                "minecraft:damage": {"durability": {"min": 1}},
                "minecraft:enchantments": [{"enchantments": "minecraft:sharpness", "levels": {"min": 2}}],
                "minecraft:attribute_modifiers": {"modifiers": {
                    "contains": [{"attribute": "minecraft:attack_damage", "id": "minecraft:base_attack_damage"}],
                    "count": [{"test": {"operation": "add_value"}, "count": 2}]
                }}
            }
        }"##,
    );
    let levels = [enchantment("minecraft:sharpness", 2)];
    let worn = enchanted(
        sword()
            .set_typed(Damage(100), &NoNames, &*SWORD_TABLE)
            .expect("a value in range"),
        &levels,
        &NoNames,
        &*SWORD_TABLE,
    )
    .expect("sorted levels in range");
    let subject = ItemSubject::Stack(&worn);
    assert!(
        predicate.matches(subject, &SWORD_TABLE),
        "the stack meets each test"
    );

    let before = allocations();
    let passes = predicate.matches(subject, &SWORD_TABLE);
    let allocations = allocations() - before;

    assert!(passes, "the stack meets each test");
    assert_eq!(allocations, 0, "an item match allocated");
}
