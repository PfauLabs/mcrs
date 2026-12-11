use bevy_ecs::entity::Entity;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::MaxStackSize;

use crate::Stacks;

pub const SLOT_LIMIT: u8 = 99;

#[must_use]
pub fn capacity(stacks: &Stacks, stack: Entity) -> u8 {
    let max: Option<MaxStackSize> = stacks.view(stack).and_then(|view| Holds::get(&view));
    MaxStackSize::capacity(max)
}
