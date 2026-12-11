use alloc::vec::Vec;
use bevy_ecs::component::Component;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::SlotStack;

#[derive(Component, Clone, Debug, Default)]
pub struct EnderItems(pub Vec<SlotStack<ItemStack>>);
