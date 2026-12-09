use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_item_stack::ItemStack;

use crate::Gift;
use crate::InSlot;
use crate::Request;
use crate::SlotChanged;
use crate::SlotRef;
use crate::Slots;
use crate::commit::commit;
use crate::give::Overflow;
use crate::give::give;
use crate::placement::Placement;
use crate::slot_changed::write_slot_changed;
use crate::spawn_stack::spawn_stack;

pub trait HolderCommandsExt {
    fn give(&mut self, gift: impl Into<Gift>) -> &mut Self;

    fn give_or_drop(&mut self, gift: impl Into<Gift>, pos: DVec3) -> &mut Self;

    fn request(&mut self, request: Request) -> &mut Self;

    fn load_inventory(&mut self, values: Vec<Option<ItemStack>>) -> &mut Self;
}

impl HolderCommandsExt for EntityCommands<'_> {
    fn give(&mut self, gift: impl Into<Gift>) -> &mut Self {
        let gift = gift.into();
        self.queue_silenced(move |entity: EntityWorldMut| {
            let holder = entity.id();
            give(entity.into_world_mut(), holder, gift, Overflow::Keep);
        })
    }

    fn give_or_drop(&mut self, gift: impl Into<Gift>, pos: DVec3) -> &mut Self {
        let gift = gift.into();
        self.queue_silenced(move |entity: EntityWorldMut| {
            let holder = entity.id();
            give(entity.into_world_mut(), holder, gift, Overflow::Drop(pos));
        })
    }

    fn request(&mut self, request: Request) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let holder = entity.id();
            commit(entity.into_world_mut(), holder, request);
        })
    }

    fn load_inventory(&mut self, values: Vec<Option<ItemStack>>) -> &mut Self {
        self.queue_silenced(move |entity: EntityWorldMut| {
            let holder = entity.id();
            load_inventory(entity.into_world_mut(), holder, values);
        })
    }
}

fn load_inventory(world: &mut World, holder: Entity, values: Vec<Option<ItemStack>>) {
    let Ok(mut entity) = world.get_entity_mut(holder) else {
        return;
    };
    let emptied: Vec<u16> = entity.get::<Slots>().map_or_else(Vec::new, |slots| {
        (slots.iter().enumerate())
            .filter(|(index, stack)| {
                stack.is_some() && values.get(*index).is_none_or(Option::is_none)
            })
            .filter_map(|(index, _)| u16::try_from(index).ok())
            .collect()
    });
    entity.insert(Slots::new(values.len()));
    for index in emptied {
        let slot = SlotRef { holder, index };
        write_slot_changed(world.get_resource_mut::<Messages<SlotChanged>>(), slot);
    }
    for (index, value) in values.into_iter().enumerate() {
        let Ok(index) = u16::try_from(index) else {
            break;
        };
        let Some(value) = value else {
            continue;
        };
        let entity = world.spawn_empty();
        let stack = entity.id();
        spawn_stack(entity, value);
        Placement::Slot(InSlot::new(holder, index)).apply(world, stack);
    }
}
