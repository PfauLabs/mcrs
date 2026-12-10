use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_item_component::MaxStackSize;
use mcrs_minecraft_item_stack::StackView;

const LARGEST: i32 = 99;

pub(crate) fn max_count(stacks: &Stacks, stack: Entity) -> u8 {
    let max = (stacks.view(stack))
        .and_then(|view| view.get::<MaxStackSize>().map(|max| max.0))
        .unwrap_or(1);
    u8::try_from(max.clamp(1, LARGEST)).unwrap_or(1)
}
