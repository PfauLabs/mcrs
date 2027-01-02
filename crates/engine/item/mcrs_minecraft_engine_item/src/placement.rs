use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_motion_state::Transform;

use crate::Dropped;
use mcrs_minecraft_engine_slots::InSlot;
use mcrs_minecraft_engine_slots::Slots;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Slot(InSlot),
    World(DVec3),
    Nowhere,
}

impl Placement {
    #[must_use]
    pub fn of(world: &World, stack: Entity) -> Option<Self> {
        let entity = world.get_entity(stack).ok()?;
        entity.get::<Kind>()?;
        let dropped = entity
            .get::<Transform>()
            .filter(|_| entity.contains::<Dropped>());
        let placement = match (entity.get::<InSlot>(), dropped) {
            (Some(slot), _) => Self::Slot(*slot),
            (None, Some(transform)) => Self::World(transform.translation),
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
                    entity.remove::<(Dropped, Transform)>();
                }
            }
            Self::World(pos) => {
                entity.insert(Dropped(()));
                entity.insert(Transform::from_translation(pos));
            }
            Self::Nowhere => {
                entity.remove::<(InSlot, Dropped, Transform)>();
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
    let exists =
        (world.get::<Slots>(holder)).is_some_and(|slots| slots.has_slot(usize::from(index)));
    if exists {
        Placement::Slot(InSlot::new_raw(holder, index)).apply_raw(world, stack);
    }
}
