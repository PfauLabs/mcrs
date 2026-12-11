use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::system::SystemState;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_component::Patch;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;

use crate::fixture::PLAIN;
use crate::fixture::SWORD;
use crate::fixture::TABLE;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::repair_cost;
use crate::fixture::spawn;
use crate::fixture::value;
use crate::fixture::with_repair_cost;
use crate::fixture::without_repair_cost;

#[test]
fn the_view_follows_the_prototype_and_the_patch() {
    let cases = [
        (ItemStack::new(SWORD, count(1)), Some(3)),
        (
            with_repair_cost(ItemStack::new(SWORD, count(1)), 5),
            Some(5),
        ),
        (without_repair_cost(ItemStack::new(SWORD, count(1))), None),
        (ItemStack::new(PLAIN, count(1)), None),
    ];
    let mut app = app();
    for (stack, expected) in cases {
        let world = app.world_mut();
        let entity = spawn(world, stack.clone());
        let mut state = SystemState::<Stacks>::new(world);
        let stacks = state.get_mut(world).unwrap();
        let view = stacks.view(entity).unwrap();

        let read = view.value(repair_cost()).map(ValueView::of);
        let read = read.map(|read| match read {
            Ok(ValueView::Leaf(Leaf::Int(cost))) => Ok(cost),
            other => Err(format!("{other:?}")),
        });
        assert_eq!(read, expected.map(Ok), "{stack:?}");
    }
}

#[test]
fn reset_gives_back_the_prototype_components() {
    let mut app = app();
    let world = app.world_mut();
    let patched = ItemStack::new(SWORD, count(1))
        .set_typed(Damage(2), &NoNames, &*TABLE)
        .expect("a value in range");
    let entity = spawn(world, patched);
    world.commands().entity(entity).reset::<Damage>();
    world.flush();

    assert!(
        value(world, entity).is_some_and(|stack| stack.exact(&ItemStack::new(SWORD, count(1))))
    );
}

#[test]
fn set_of_the_stored_value_leaves_it_unchanged() {
    let mut app = app();
    let world = app.world_mut();
    let entity = spawn(
        world,
        ItemStack::new(SWORD, count(1))
            .set_typed(Damage(2), &NoNames, &*TABLE)
            .expect("a value in range"),
    );
    world.clear_trackers();
    world.commands().entity(entity).set(Damage(2));
    world.flush();

    let patch = world.entity(entity).get_ref::<Patch>().unwrap();
    assert!(!patch.is_changed());
}
