use crate::HandAction;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::Message;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_item_stack::ItemStack;

#[derive(Message, EntityEvent, Clone, Debug)]
pub struct PlayerInventoryAction {
    #[event_target]
    pub player: Entity,
    pub kind: InventoryActionKind,
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum InventoryActionKind {
    Hand(HandAction),
    SelectSlot(u8),
    CreativeSet {
        slot: SlotRef,
        stack: Option<ItemStack>,
    },
    CreativeDrop(ItemStack),
    PickItem(ItemStack),
}
