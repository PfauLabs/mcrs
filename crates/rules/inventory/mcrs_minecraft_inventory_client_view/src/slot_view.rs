use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::matches_hashed;
use mcrs_minecraft_item_stack_wire::HashedStack;

#[derive(Clone, Debug, Default)]
pub enum SlotView {
    #[default]
    Unknown,
    Stack(Option<ItemStack>),
    Hashed(Option<HashedStack>),
}

impl SlotView {
    #[must_use]
    pub fn matches<L: NameLookup>(
        &self,
        stack: Option<&ItemStack>,
        names: &L,
        scratch: &mut HashScratch,
    ) -> bool {
        match self {
            Self::Unknown => false,
            Self::Stack(sent) => ItemStack::exact_option(sent.as_ref(), stack),
            Self::Hashed(hashed) => matches_hashed(
                hashed.as_ref(),
                stack.map(ItemStack::as_template),
                names,
                scratch,
            )
            .unwrap_or(false),
        }
    }
}
