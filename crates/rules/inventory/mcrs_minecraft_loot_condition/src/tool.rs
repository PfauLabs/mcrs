use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_resource_id::Id;

const NO_PROTOTYPES: &[Prototype] = &[];

#[derive(Clone, Copy, Debug)]
pub enum Tool<'a> {
    Empty,
    Stack(&'a ItemStack),
}

impl Tool<'_> {
    #[must_use]
    pub fn item(&self) -> Option<Kind> {
        match self {
            Tool::Empty => None,
            Tool::Stack(stack) => Some(stack.kind()),
        }
    }

    #[must_use]
    pub fn level(&self, enchantment: Id<Enchantment>) -> u32 {
        let Tool::Stack(stack) = *self else {
            return 0;
        };
        enchantment_level(stack.kind(), stack.count(), stack.patch(), enchantment)
    }
}

pub(crate) fn enchantment_level(
    kind: Kind,
    count: Count,
    patch: &[PatchEntry],
    enchantment: Id<Enchantment>,
) -> u32 {
    let view = StackWithTable::from_parts(kind, count, patch, NO_PROTOTYPES);
    let held: Option<Enchantments<'_>> = Holds::get(&view);
    held.and_then(|held| held.level(enchantment))
        .map_or(0, |level| u32::from(level.get()))
}

impl<'a> From<Tool<'a>> for ItemSubject<'a> {
    fn from(tool: Tool<'a>) -> Self {
        match tool {
            Tool::Empty => ItemSubject::Empty,
            Tool::Stack(stack) => ItemSubject::from(stack),
        }
    }
}
