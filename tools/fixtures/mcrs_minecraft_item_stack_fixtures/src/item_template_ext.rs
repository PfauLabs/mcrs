use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::PatchEntry;

pub trait ItemTemplateExt {
    #[must_use]
    fn with_entry(self, entry: PatchEntry) -> Self;
}

impl ItemTemplateExt for ItemTemplate {
    fn with_entry(mut self, entry: PatchEntry) -> Self {
        self.put_entry(entry);
        self
    }
}
