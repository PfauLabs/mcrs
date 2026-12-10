use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::system::SystemState;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::Patch;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::StackView;

use crate::fixture::PLAIN;
use crate::fixture::SWORD;
use crate::fixture::TABLE;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::spawn;
use crate::fixture::value;

#[test]
fn the_view_follows_the_prototype_and_the_patch() {
    let cases = [
        (
            ItemStack::new(SWORD, count(1)),
            Some(EnchantmentGlintOverride(false)),
            Some(RepairCost(3)),
        ),
        (
            ItemStack::new(SWORD, count(1))
                .set(EnchantmentGlintOverride(true), &*TABLE)
                .set(RepairCost(5), &*TABLE),
            Some(EnchantmentGlintOverride(true)),
            Some(RepairCost(5)),
        ),
        (
            ItemStack::new(SWORD, count(1))
                .unset::<EnchantmentGlintOverride>(&*TABLE)
                .unset::<RepairCost>(&*TABLE),
            None,
            None,
        ),
        (ItemStack::new(PLAIN, count(1)), None, None),
    ];
    let mut app = app();
    for (stack, rarity, repair_cost) in cases {
        let world = app.world_mut();
        let entity = spawn(world, stack.clone());
        let mut state = SystemState::<Stacks>::new(world);
        let stacks = state.get_mut(world).unwrap();
        let view = stacks.view(entity).unwrap();

        assert_eq!(
            view.get::<EnchantmentGlintOverride>(),
            rarity.as_ref(),
            "{stack:?}"
        );
        assert_eq!(view.get::<RepairCost>(), repair_cost.as_ref(), "{stack:?}");
    }
}

#[test]
fn reset_gives_back_the_prototype_components() {
    let mut app = app();
    let world = app.world_mut();
    let patched = ItemStack::new(SWORD, count(1))
        .unset::<EnchantmentGlintOverride>(&*TABLE)
        .set(RepairCost(5), &*TABLE);
    let entity = spawn(world, patched);
    world
        .commands()
        .entity(entity)
        .reset::<EnchantmentGlintOverride>()
        .reset::<RepairCost>();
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
        ItemStack::new(SWORD, count(1)).set(RepairCost(5), &*TABLE),
    );
    world.clear_trackers();
    world.commands().entity(entity).set(RepairCost(5));
    world.flush();

    let patch = world.entity(entity).get_ref::<Patch>().unwrap();
    assert!(!patch.is_changed());
}
