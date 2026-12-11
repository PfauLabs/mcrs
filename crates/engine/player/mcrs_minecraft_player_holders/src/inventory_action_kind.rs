use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_item_stack::ItemStack;

use crate::HandAction;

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
}
