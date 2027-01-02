use bevy_ecs::component::Component;
use mcrs_minecraft_item_stack_wire::WireStack;

pub(crate) const ITEM_STACK_INDEX: u8 = 8;

#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct ItemEntityStack(pub WireStack);

impl Default for ItemEntityStack {
    fn default() -> Self {
        Self(WireStack::EMPTY)
    }
}
