use bevy_ecs::entity::Entity;

use crate::Stacks;

pub const SLOT_LIMIT: u8 = 99;

#[must_use]
pub fn capacity(stacks: &Stacks, stack: Entity) -> u8 {
    stacks.view(stack).map_or(1, |view| view.max_stack_size())
}
