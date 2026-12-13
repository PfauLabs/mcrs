use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, Messages};
use bevy_ecs::system::In;
use bevy_ecs::system::ParamSet;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;

use crate::Dropped;
use crate::Stacks;
use crate::capacity::capacity;
use crate::placement::Placement;
use crate::spawn_stack::spawn_stack;
use mcrs_minecraft_engine_slots::InSlot;
use mcrs_minecraft_engine_slots::SlotChanged;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_engine_slots::touch;

#[derive(Clone, Debug)]
pub enum Gift {
    Stack(Entity),
    Value(ItemStack),
}

impl From<Entity> for Gift {
    fn from(stack: Entity) -> Self {
        Self::Stack(stack)
    }
}

impl From<ItemStack> for Gift {
    fn from(value: ItemStack) -> Self {
        Self::Value(value)
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    pub holder: Entity,
    pub stack: Option<Entity>,
    pub remainder: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Overflow {
    Keep,
    Drop(DVec3),
}

pub(crate) fn give(world: &mut World, holder: Entity, gift: Gift, overflow: Overflow) {
    if world.get::<Slots>(holder).is_none() {
        return;
    }
    let (stack, origin) = match gift {
        Gift::Stack(stack) => (stack, Origin::Existing),
        Gift::Value(value) => {
            let entity = world.spawn_empty();
            let stack = entity.id();
            spawn_stack(entity, value);
            (stack, Origin::Spawned)
        }
    };
    match (put_in(world, holder, stack, overflow), origin) {
        (Some(given), _) => {
            world.write_message(given);
        }
        (None, Origin::Spawned) => {
            world.despawn(stack);
        }
        (None, Origin::Existing) => {}
    }
}

enum Origin {
    Existing,
    Spawned,
}

pub(crate) fn put_in(
    world: &mut World,
    holder: Entity,
    stack: Entity,
    overflow: Overflow,
) -> Option<Given> {
    world.get::<Kind>(stack)?;
    let merged = (world
        .run_system_cached_with(merge_into, Offer { holder, stack })
        .ok())??;
    let mut given = Given {
        holder,
        stack: merged.first,
        remainder: None,
    };
    let Some(rest) = Count::new(merged.rest) else {
        world.despawn(stack);
        return Some(given);
    };
    let mut entity = world.get_entity_mut(stack).ok()?;
    if entity.get::<Count>() != Some(&rest) {
        entity.insert(rest);
        touch(&mut entity);
    }
    let in_holder = entity
        .get::<InSlot>()
        .is_some_and(|slot| slot.holder() == holder);
    let free = world.get::<Slots>(holder).and_then(Slots::first_free);
    let placement = match (in_holder, free, overflow) {
        (true, _, _) => None,
        (false, Some(index), _) => Some(Placement::Slot(InSlot::new_raw(holder, index))),
        (false, None, Overflow::Keep) => {
            given.remainder = Some(stack);
            None
        }
        (false, None, Overflow::Drop(pos)) => {
            given.remainder = Some(stack);
            Some(Placement::World(Dropped { pos }))
        }
    };
    if given.remainder.is_none() {
        given.stack.get_or_insert(stack);
    }
    if let Some(placement) = placement {
        placement.apply_raw(world, stack);
    }
    Some(given)
}

struct Offer {
    pub(crate) holder: Entity,
    pub(crate) stack: Entity,
}

struct Merged {
    pub(crate) rest: u8,
    pub(crate) first: Option<Entity>,
}

fn merge_into(
    In(offer): In<Offer>,
    holders: Query<&Slots>,
    mut stacks: ParamSet<(Stacks, Query<(&mut Count, Option<&InSlot>)>)>,
    mut changes: Option<ResMut<Messages<SlotChanged>>>,
) -> Option<Merged> {
    let slots = holders.get(offer.holder).ok()?;
    let reader = stacks.p0();
    let mut rest = reader.count(offer.stack)?.get();
    let capacity = capacity(&reader, offer.stack);
    let mut first = None;
    for target in slots.occupied() {
        if rest == 0 {
            break;
        }
        if target == offer.stack {
            continue;
        }
        let reader = stacks.p0();
        let Some(count) = reader.count(target) else {
            continue;
        };
        let room = capacity.saturating_sub(count.get());
        if room == 0 || !reader.mergeable(offer.stack, target) {
            continue;
        }
        let moved = rest.min(room);
        let Some(next) = count.get().checked_add(moved).and_then(Count::new) else {
            continue;
        };
        let mut counts = stacks.p1();
        let Ok((mut count, slot)) = counts.get_mut(target) else {
            continue;
        };
        count.set_if_neq(next);
        if let (Some(changes), Some(slot)) = (changes.as_mut(), slot) {
            changes.write(SlotChanged {
                slot: slot.slot_ref(),
            });
        }
        rest = rest.saturating_sub(moved);
        first.get_or_insert(target);
    }
    Some(Merged { rest, first })
}
