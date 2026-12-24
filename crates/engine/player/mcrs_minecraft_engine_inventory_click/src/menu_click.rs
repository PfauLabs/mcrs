use mcrs_minecraft_engine_inventory_menu::EntryPressed;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_click::Operations;

use crate::click_slots::StackHandle;

pub enum MenuClick<'a> {
    Operations(ClickOperations<'a>),
    Press(EntryPressed),
}

#[derive(Clone, Copy)]
pub struct ClickOperations<'a>(pub(crate) &'a Operations<SlotRef, StackHandle>);

impl ClickOperations<'_> {
    #[must_use]
    pub fn request(&self, id: RequestId) -> Request {
        (self.0.iter())
            .map(|op| op.and_then_stack(|stack| Some(stack.stack.entity)))
            .fold(Request::new(id), Request::with)
    }
}
