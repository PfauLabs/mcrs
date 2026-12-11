use alloc::string::String;
use core::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ItemPredicateIssue {
    UnloadedItemTags,
    UnloadedEnchantmentTags,
    UnloadedAttributeTags,
    UnnamedEntry,
    UnreadableComponent,
    UnreadableItemPredicate(Option<String>),
}

impl fmt::Display for ItemPredicateIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let missing = match self {
            ItemPredicateIssue::UnloadedItemTags => "item tags",
            ItemPredicateIssue::UnloadedEnchantmentTags => "enchantment tags",
            ItemPredicateIssue::UnloadedAttributeTags => "attribute tags",
            ItemPredicateIssue::UnnamedEntry => {
                return f.write_str("a component of the predicate holds an unnamed id");
            }
            ItemPredicateIssue::UnreadableComponent => {
                return f.write_str("the stack codec rejects a component of the predicate");
            }
            ItemPredicateIssue::UnreadableItemPredicate(cause) => {
                f.write_str("the shape of the item predicate rejects its saved form")?;
                return match cause {
                    Some(cause) => write!(f, ": {cause}"),
                    None => Ok(()),
                };
            }
        };
        write!(f, "the registry set has no {missing}")
    }
}

impl core::error::Error for ItemPredicateIssue {}
