use alloc::boxed::Box;
use alloc::vec;
use core::iter;
use core::mem;
use core::num::NonZeroUsize;

use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::message::Messages;
use bevy_ecs::system::Query;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_numeric::Divisor;

use crate::Selected;
use crate::SlotChanged;
use crate::write_slot_changed;

const WORD: NonZeroUsize = NonZeroUsize::new(u64::BITS as usize).unwrap();

#[derive(Component, Clone, Debug)]
#[component(storage = "SparseSet", on_discard = despawn_stacks)]
pub struct Slots {
    len: usize,
    stacks: Box<[Option<Entity>]>,
    occupied: Box<[u64]>,
}

impl Slots {
    #[must_use]
    pub fn new(size: usize) -> Self {
        Self {
            len: size.min(usize::from(u16::MAX) + 1),
            stacks: Box::default(),
            occupied: Box::default(),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<Entity> {
        self.stacks.get(index).copied().flatten()
    }

    #[must_use]
    pub fn selected(&self, selected: Selected) -> Option<Entity> {
        self.get(usize::from(selected.0))
    }

    pub fn iter(&self) -> impl Iterator<Item = Option<Entity>> + '_ {
        (0..self.len).map(|index| self.get(index))
    }

    pub fn occupied(&self) -> impl Iterator<Item = Entity> + '_ {
        self.occupied_indices().filter_map(|index| self.get(index))
    }

    #[must_use]
    pub fn first_free(&self) -> Option<u16> {
        let index = if self.stacks.is_empty() {
            0
        } else {
            (self.occupied.iter().enumerate()).find_map(|(word, &bits)| {
                set_bits(!bits).next().map(|bit| word * WORD.get() + bit)
            })?
        };
        if index >= self.len() {
            return None;
        }
        u16::try_from(index).ok()
    }

    pub(crate) fn replace(&mut self, index: u16, stack: Option<Entity>) -> Option<Option<Entity>> {
        let index = usize::from(index);
        if index >= self.len {
            return None;
        }
        if self.stacks.is_empty() {
            if stack.is_none() {
                return Some(None);
            }
            self.allocate();
        }
        let slot = self.stacks.get_mut(index)?;
        let previous = mem::replace(slot, stack);
        if let Some(bits) = self.occupied.get_mut(index / WORD) {
            let bit = 1u64 << (index % WORD);
            match stack {
                Some(_) => *bits |= bit,
                None => *bits &= !bit,
            }
        }
        Some(previous)
    }

    fn allocate(&mut self) {
        let words = Divisor::<NonZeroUsize>::new(WORD).div_ceil(self.len);
        self.stacks = vec![None; self.len].into_boxed_slice();
        self.occupied = vec![0; words].into_boxed_slice();
    }

    fn first_occupied(&self, from: usize) -> Option<(usize, Entity)> {
        let index = self.occupied_indices().find(|&index| index >= from)?;
        Some((index, self.get(index)?))
    }

    fn occupied_indices(&self) -> impl Iterator<Item = usize> + '_ {
        (self.occupied.iter().enumerate())
            .flat_map(|(word, &bits)| set_bits(bits).map(move |bit| word * WORD.get() + bit))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlotRef {
    pub holder: Entity,
    pub index: u16,
}

impl SlotRef {
    #[must_use]
    pub fn stack(self, holders: &Query<&Slots>) -> Option<Entity> {
        holders.get(self.holder).ok()?.get(usize::from(self.index))
    }
}

fn set_bits(mut word: u64) -> impl Iterator<Item = usize> {
    iter::from_fn(move || {
        if word == 0 {
            return None;
        }
        let bit = usize::try_from(word.trailing_zeros()).ok()?;
        word &= word - 1;
        Some(bit)
    })
}

fn despawn_stacks(mut world: DeferredWorld, context: HookContext) {
    let holder = context.entity;
    let mut next = 0;
    while let Some((index, stack)) =
        (world.get::<Slots>(holder)).and_then(|slots| slots.first_occupied(next))
    {
        next = index + 1;
        world.commands().entity(stack).try_despawn();
        if let Ok(index) = u16::try_from(index) {
            write_slot_changed(
                world.get_resource_mut::<Messages<SlotChanged>>(),
                SlotRef { holder, index },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::world::World;

    use super::*;

    #[test]
    fn the_occupancy_bit_of_each_slot_follows_its_content() {
        let mut world = World::new();
        let stack = world.spawn_empty().id();
        let mut slots = Slots::new(130);
        let writes = [
            (0, true),
            (63, true),
            (64, true),
            (129, true),
            (63, false),
            (0, false),
        ];
        for (index, occupied) in writes {
            slots.replace(index, occupied.then_some(stack));
            for index in 0..slots.len() {
                let bit = (slots.occupied[index / WORD] >> (index % WORD)) & 1 == 1;
                assert_eq!(bit, slots.get(index).is_some(), "slot {index}");
            }
        }
    }
}
