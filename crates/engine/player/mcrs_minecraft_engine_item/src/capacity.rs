use bevy_ecs::entity::Entity;
use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::MaxStackSize;
use mcrs_minecraft_item_stack::StackView;
use mcrs_minecraft_item_stack::StackWithTable;

use crate::Stacks;

pub const SLOT_LIMIT: u8 = 99;

#[must_use]
pub fn capacity(stacks: &Stacks, stack: Entity) -> u8 {
    let view = stacks.view(stack);
    Count::capacity(view.as_ref().and_then(StackWithTable::get::<MaxStackSize>))
}
