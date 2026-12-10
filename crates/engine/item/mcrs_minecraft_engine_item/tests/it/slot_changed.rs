use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_stack::ItemStack;

use crate::fixture::PLAIN;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::spawn;

struct Case {
    name: &'static str,
    command: fn(&mut World, Entity, Entity),
    changed: &'static [u16],
}

const CASES: [Case; 5] = [
    Case {
        name: "put_at",
        command: |world, holder, _| {
            let stack = spawn(world, ItemStack::new(PLAIN, count(1)));
            world.commands().entity(stack).put_at(holder, 1);
        },
        changed: &[1],
    },
    Case {
        name: "consume",
        command: |world, _, stack| {
            world.commands().entity(stack).consume(1);
        },
        changed: &[0],
    },
    Case {
        name: "set",
        command: |world, _, stack| {
            world
                .commands()
                .entity(stack)
                .set(EnchantmentGlintOverride(true));
        },
        changed: &[0],
    },
    Case {
        name: "a merge by give",
        command: |world, holder, _| {
            world
                .commands()
                .entity(holder)
                .give(ItemStack::new(PLAIN, count(3)));
        },
        changed: &[0],
    },
    Case {
        name: "load_inventory",
        command: |world, holder, _| {
            let values = vec![None, Some(ItemStack::new(PLAIN, count(1))), None];
            world.commands().entity(holder).load_inventory(values);
        },
        changed: &[0, 1],
    },
];

#[test]
fn each_slot_write_writes_slot_changed_for_each_changed_slot() {
    for case in CASES {
        let mut app = app();
        let world = app.world_mut();
        let holder = world.spawn(Slots::new(3)).id();
        let stack = spawn(world, ItemStack::new(PLAIN, count(5)));
        world.commands().entity(stack).put_at(holder, 0);
        world.flush();
        world.resource_mut::<Messages<SlotChanged>>().clear();

        (case.command)(world, holder, stack);
        world.flush();

        let mut changed: Vec<u16> = world
            .resource_mut::<Messages<SlotChanged>>()
            .drain()
            .map(|message| {
                assert_eq!(message.slot.holder, holder, "{}", case.name);
                message.slot.index
            })
            .collect();
        changed.sort_unstable();
        changed.dedup();
        assert_eq!(changed, case.changed, "{}", case.name);
    }
}
