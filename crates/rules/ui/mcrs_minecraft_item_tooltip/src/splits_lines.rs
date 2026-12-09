use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

use crate::tooltip_display::TooltipDisplay;

#[must_use]
pub fn splits_lines(stack: &ItemStack, items: &ItemTable) -> bool {
    let view = StackWithTable::new(stack, items);
    let display: Option<TooltipDisplay<'_>> = view.get();
    display.is_none_or(|display| display.split_lines)
}
