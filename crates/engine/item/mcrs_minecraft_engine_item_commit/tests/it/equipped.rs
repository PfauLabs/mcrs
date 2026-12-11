use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::Equipped;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_stack::ItemStack;

use crate::fixture::PLAIN;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::request_id;
use crate::fixture::spawn;

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn equipped(world: &mut World) -> Vec<Entity> {
    let mut stacks: Vec<Entity> = (world.query_filtered::<Entity, With<Equipped>>())
        .iter(world)
        .collect();
    stacks.sort();
    stacks
}

#[test]
fn a_request_that_swaps_across_holders_equips_the_stacks_in_the_selected_slots() {
    let mut app = app();
    let world = app.world_mut();
    let a = world.spawn((Slots::new(4), Selected(0))).id();
    let b = world.spawn((Slots::new(4), Selected(1))).id();
    let stacks = [(a, 0), (a, 1), (b, 1)].map(|(holder, index)| {
        let stack = spawn(world, ItemStack::new(PLAIN, count(1)));
        world.commands().entity(stack).put_at(holder, index);
        stack
    });
    world.flush();
    tick(&mut app);

    let world = app.world_mut();
    let left = SlotRef {
        holder: a,
        index: 1,
    };
    let right = SlotRef {
        holder: b,
        index: 1,
    };
    let request = Request::new(request_id(world)).with(Op::Swap { left, right });
    world.commands().entity(a).request(request);
    world.flush();
    tick(&mut app);

    let mut expected = vec![stacks[0], stacks[1]];
    expected.sort();
    assert_eq!(equipped(app.world_mut()), expected);
}
