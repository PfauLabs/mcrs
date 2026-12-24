use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_inventory_menu::EntryPressed;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_click::Operations;
use mcrs_minecraft_inventory_transaction::Op;

use crate::click_slots::StackHandle;

pub enum MenuClick<'a> {
    Operations(ClickOperations<'a>),
    Press(EntryPressed),
}

#[derive(Clone, Copy)]
pub struct ClickOperations<'a>(pub(crate) &'a Operations<SlotRef, StackHandle>);

impl ClickOperations<'_> {
    fn iter(&self) -> impl Iterator<Item = Op<SlotRef, Entity>> + '_ {
        self.0.iter().map(|op| match op {
            Op::Split { from, to, count } => Op::Split { from, to, count },
            Op::Merge { from, to } => Op::Merge { from, to },
            Op::Swap { left, right } => Op::Swap { left, right },
            Op::Set { slot, stack, count } => Op::Set {
                slot,
                stack: stack.map(|stack| stack.stack.entity),
                count,
            },
            Op::Drop { from, count } => Op::Drop { from, count },
        })
    }

    #[must_use]
    pub fn request(&self, id: RequestId) -> Request {
        self.iter().fold(Request::new(id), Request::with)
    }
}
