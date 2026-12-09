use alloc::vec::Vec;

use mcrs_minecraft_creative_report::CreativeReport;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_stack::ItemStack;

use crate::CreativeContent;
use crate::SessionInputs;

#[derive(Clone, Debug, Default)]
pub struct BuiltCreativeContent {
    pub content: CreativeContent,
    pub search_stacks: Vec<ItemStack>,
}

impl BuiltCreativeContent {
    #[must_use]
    pub fn build<L: NameLookup>(report: &CreativeReport, session: SessionInputs<'_, L>) -> Self {
        let (content, search_stacks) = CreativeContent::collect(report, session);
        Self {
            content,
            search_stacks,
        }
    }
}
