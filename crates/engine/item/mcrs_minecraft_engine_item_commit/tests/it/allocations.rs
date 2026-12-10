use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::Schedules;
use bevy_ecs::schedule::SingleThreadedExecutor;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_item_commit::RequestCommandsExt;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_slot_gate::Gate;
use mcrs_minecraft_engine_slot_gate::SlotAccess;
use mcrs_minecraft_engine_slot_gate::SlotPolicy;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_test_alloc::allocations;

use crate::fixture::PLAIN;
use crate::fixture::app;
use crate::fixture::count;
use crate::fixture::request_id;

const WARM_UP: u8 = 3;
const MEASURED: u8 = 32;

fn holder_with(world: &mut World, items: u8, policy: Option<SlotPolicy>) -> Entity {
    let holder = world.spawn(Slots::new(1)).id();
    if let Some(policy) = policy {
        world.entity_mut(holder).insert(policy);
    }
    let stack = world
        .commands()
        .spawn_stack(ItemStack::new(PLAIN, count(items)))
        .id();
    world.commands().entity(stack).put_at(holder, 0);
    world.flush();
    holder
}

fn allocations_of_hopper_moves(policy: Option<SlotPolicy>) -> usize {
    let mut app = app();
    for (_, schedule) in app.world_mut().resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::default());
    }
    let source = holder_with(app.world_mut(), 64, policy.clone());
    let target = holder_with(app.world_mut(), 1, policy);
    let from = SlotRef {
        holder: source,
        index: 0,
    };
    let to = SlotRef {
        holder: target,
        index: 0,
    };
    let hop = |app: &mut App| {
        let world = app.world_mut();
        let request = Request::new(request_id(world)).with(Op::Split { from, to, count: 1 });
        world.commands().entity(source).request(request);
        world.flush();
        app.update();
    };
    for _ in 0..WARM_UP {
        hop(&mut app);
    }

    let before = allocations();
    for _ in 0..MEASURED {
        hop(&mut app);
    }
    let moved = allocations() - before;

    let items = |holder: Entity| {
        let world = app.world();
        let stack = world.get::<Slots>(holder).unwrap().get(0).unwrap();
        world.get::<Count>(stack).unwrap().get()
    };
    let hops = WARM_UP + MEASURED;
    assert_eq!((items(source), items(target)), (64 - hops, 1 + hops));
    moved
}

#[test]
fn a_hopper_move_of_an_unpatched_stack_allocates_nothing() {
    assert_eq!(allocations_of_hopper_moves(None), 0);
}

#[test]
fn a_hopper_move_under_a_policy_of_constants_allocates_nothing() {
    let mut policy = SlotPolicy::uniform(SlotAccess {
        limit: 64,
        take: Gate::Permits,
        place: Gate::Permits,
    });
    policy.set(
        1,
        SlotAccess {
            limit: 1,
            take: Gate::Refuses,
            place: Gate::Refuses,
        },
    );
    assert_eq!(allocations_of_hopper_moves(Some(policy)), 0);
}
