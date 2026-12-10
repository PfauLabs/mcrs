use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_item_component::Kind;

use crate::Dropped;
use mcrs_minecraft_engine_slots::InSlot;
use mcrs_minecraft_engine_slots::Slots;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Slot(InSlot),
    World(Dropped),
    Nowhere,
}

impl Placement {
    #[must_use]
    pub fn of(world: &World, stack: Entity) -> Option<Self> {
        let entity = world.get_entity(stack).ok()?;
        entity.get::<Kind>()?;
        let placement = match (entity.get::<InSlot>(), entity.get::<Dropped>()) {
            (Some(slot), _) => Self::Slot(*slot),
            (None, Some(dropped)) => Self::World(*dropped),
            (None, None) => Self::Nowhere,
        };
        Some(placement)
    }

    pub fn apply_raw(self, world: &mut World, stack: Entity) {
        let Ok(mut entity) = world.get_entity_mut(stack) else {
            return;
        };
        if !entity.contains::<Kind>() {
            return;
        }
        match self {
            Self::Slot(slot) => {
                if entity.get::<InSlot>() != Some(&slot) {
                    entity.insert(slot);
                }
                if entity.get::<InSlot>() == Some(&slot) {
                    entity.remove::<Dropped>();
                }
            }
            Self::World(dropped) => {
                entity.insert(dropped);
            }
            Self::Nowhere => {
                entity.remove::<(InSlot, Dropped)>();
            }
        }
    }
}

pub(crate) fn swap(world: &mut World, stack: Entity, other: Entity) {
    if stack == other {
        return;
    }
    let (Some(mine), Some(theirs)) = (Placement::of(world, stack), Placement::of(world, other))
    else {
        return;
    };
    theirs.apply_raw(world, stack);
    mine.apply_raw(world, other);
}

pub(crate) fn put_at(world: &mut World, stack: Entity, holder: Entity, index: u16) {
    let exists = (world.get::<Slots>(holder)).is_some_and(|slots| usize::from(index) < slots.len());
    if exists {
        Placement::Slot(InSlot::new_raw(holder, index)).apply_raw(world, stack);
    }
}
