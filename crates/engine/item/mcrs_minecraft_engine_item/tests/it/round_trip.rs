use bevy_ecs::system::SystemState;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;

use crate::fixture::FOOD;
use crate::fixture::LORED;
use crate::fixture::PLAIN;
use crate::fixture::SWORD;
use crate::fixture::TABLE;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::spawn;
use crate::fixture::value;
use crate::fixture::with_repair_cost;
use crate::fixture::without_repair_cost;

#[test]
fn to_value_gives_back_the_spawned_stack() {
    let stacks = [
        ItemStack::new(PLAIN, count(64)),
        with_repair_cost(
            ItemStack::new(SWORD, count(1))
                .set_typed(Damage(2), &NoNames, &*TABLE)
                .expect("a value in range"),
            9,
        ),
        without_repair_cost(ItemStack::new(LORED, count(3))),
        with_repair_cost(ItemStack::new(FOOD, count(7)), 4),
    ];
    let mut app = app();
    for stack in stacks {
        let world = app.world_mut();
        let entity = spawn(world, stack.clone());
        assert!(value(world, entity).is_some_and(|value| value.exact(&stack)));
    }
}

#[test]
fn equals_value_holds_for_the_value_of_the_stack_and_fails_for_a_changed_entry() {
    let rows = [
        (
            ItemStack::new(SWORD, count(1))
                .set_typed(Damage(2), &NoNames, &*TABLE)
                .expect("a value in range"),
            ItemStack::new(SWORD, count(1))
                .set_typed(Damage(1), &NoNames, &*TABLE)
                .expect("a value in range"),
        ),
        (
            ItemStack::new(SWORD, count(1))
                .set_typed(Damage(0), &NoNames, &*TABLE)
                .expect("a value in range"),
            ItemStack::new(SWORD, count(1))
                .set_typed(Damage(1), &NoNames, &*TABLE)
                .expect("a value in range"),
        ),
        (
            without_repair_cost(ItemStack::new(LORED, count(3))),
            ItemStack::new(LORED, count(3)),
        ),
    ];
    let mut app = app();
    for (spawned, changed) in rows {
        let world = app.world_mut();
        let entity = spawn(world, spawned.clone());
        let mut state = SystemState::<Stacks>::new(world);
        let mut stacks = state.get_mut(world).unwrap();
        let value = stacks.to_value(entity).unwrap();
        assert!(stacks.equals_value(entity, &value), "{spawned:?}");
        assert!(!stacks.equals_value(entity, &changed), "{spawned:?}");
    }
}
