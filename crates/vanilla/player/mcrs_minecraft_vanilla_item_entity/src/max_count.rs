use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::MaxStackSize;

const LARGEST: i32 = 99;

pub(crate) fn max_count(stacks: &Stacks, stack: Entity) -> u8 {
    let max: Option<MaxStackSize> = stacks.view(stack).and_then(|view| Holds::get(&view));
    let max = max.map_or(1, |max| max.0);
    u8::try_from(max.clamp(1, LARGEST)).unwrap_or(1)
}
