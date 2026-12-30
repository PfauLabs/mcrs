use alloc::boxed::Box;

use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_hash::matches_hashed;
use mcrs_minecraft_item_stack_hash::{HashError, HashScratch};
use mcrs_minecraft_item_stack_wire::HashedStack;

#[derive(Clone, Debug, Default)]
pub enum SlotView {
    #[default]
    Unknown,
    Stack(Option<ItemStack>),
    Hashed(Option<Box<HashedStack>>),
}

impl SlotView {
    pub fn matches<L: NameIds + IdNames>(
        &self,
        stack: Option<&ItemStack>,
        names: &L,
        scratch: &mut HashScratch,
    ) -> Result<bool, HashError> {
        match self {
            Self::Unknown => Ok(false),
            Self::Stack(sent) => Ok(sent.as_ref() == stack),
            Self::Hashed(hashed) => matches_hashed(
                hashed.as_deref(),
                stack.map(ItemStack::as_template),
                names,
                scratch,
            ),
        }
    }
}
