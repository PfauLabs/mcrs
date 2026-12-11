use bevy_ecs::message::Messages;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_stack::ItemStack;

use crate::fixture::PLAIN;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::request_id;
use crate::fixture::spawn;

#[test]
fn a_request_commit_writes_slot_changed_for_each_changed_slot() {
    let mut app = app();
    let world = app.world_mut();
    let holder = world.spawn(Slots::new(3)).id();
    let stack = spawn(world, ItemStack::new(PLAIN, count(5)));
    world.commands().entity(stack).put_at(holder, 0);
    world.flush();
    world.resource_mut::<Messages<SlotChanged>>().clear();

    let from = SlotRef { holder, index: 0 };
    let to = SlotRef { holder, index: 2 };
    let request = Request::new(request_id(world)).with(Op::Split { from, to, count: 2 });
    world.commands().entity(holder).request(request);
    world.flush();

    let mut changed: Vec<u16> = world
        .resource_mut::<Messages<SlotChanged>>()
        .drain()
        .map(|message| {
            assert_eq!(message.slot.holder, holder);
            message.slot.index
        })
        .collect();
    changed.sort_unstable();
    changed.dedup();
    assert_eq!(changed, [0, 2]);
}
