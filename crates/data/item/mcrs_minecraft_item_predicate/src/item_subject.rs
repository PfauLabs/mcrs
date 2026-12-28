use mcrs_minecraft_item_stack::{Count, ItemStack, Kind, PatchEntry};

#[derive(Clone, Copy, Debug)]
pub enum ItemSubject<'a> {
    Empty,
    Stack {
        kind: Kind,
        count: Count,
        patch: &'a [PatchEntry],
    },
}

impl<'a> From<&'a ItemStack> for ItemSubject<'a> {
    fn from(stack: &'a ItemStack) -> Self {
        Self::Stack {
            kind: stack.kind(),
            count: stack.count(),
            patch: stack.patch(),
        }
    }
}
