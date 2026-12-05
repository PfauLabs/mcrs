use mcrs_minecraft_item_stack::ItemStack;

use crate::creative_tab_content::CreativeTabContent;

#[derive(Clone, Copy, Debug)]
pub enum CreativeTabView<'a> {
    Stacks(&'a [ItemStack]),
    Search {
        content: &'a CreativeTabContent,
        result: &'a [usize],
    },
}

impl<'a> CreativeTabView<'a> {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Stacks(stacks) => stacks.len(),
            Self::Search { result, .. } => result.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&'a ItemStack> {
        match self {
            Self::Stacks(stacks) => stacks.get(index),
            Self::Search { content, result } => content.search_stack(*result.get(index)?),
        }
    }
}
