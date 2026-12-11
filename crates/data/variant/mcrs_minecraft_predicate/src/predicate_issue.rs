use core::fmt;

use mcrs_minecraft_location_predicate::LocationIssue;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PredicateIssue {
    Location(LocationIssue),
    UnloadedItemTags,
    UnloadedEnchantmentTags,
    UnloadedAttributeTags,
    UnnamedEntry,
    UnreadableComponent,
    UnreadableItemPredicate,
    UnreadableEntityPredicate,
    UnloadedEntityTypeTags,
    UnloadedEntityTypes,
    UnloadedDamageTypeTags,
    NestingTooDeep,
}

impl fmt::Display for PredicateIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let missing = match self {
            PredicateIssue::Location(issue) => return fmt::Display::fmt(issue, f),
            PredicateIssue::NestingTooDeep => {
                return f.write_str("the entity predicates nest too deep");
            }
            PredicateIssue::UnloadedItemTags => "item tags",
            PredicateIssue::UnloadedEnchantmentTags => "enchantment tags",
            PredicateIssue::UnloadedAttributeTags => "attribute tags",
            PredicateIssue::UnnamedEntry => {
                return f.write_str("a component of the predicate holds an unnamed id");
            }
            PredicateIssue::UnreadableComponent => {
                return f.write_str("the stack codec rejects a component of the predicate");
            }
            PredicateIssue::UnreadableItemPredicate => {
                return f.write_str("the shape of the item predicate rejects its saved form");
            }
            PredicateIssue::UnreadableEntityPredicate => {
                return f.write_str(
                    "the shape of the effects, components or predicates of the entity predicate rejects its saved form",
                );
            }
            PredicateIssue::UnloadedEntityTypeTags => "entity type tags",
            PredicateIssue::UnloadedEntityTypes => "entity type registry",
            PredicateIssue::UnloadedDamageTypeTags => "damage type tags",
        };
        write!(f, "the registry set has no {missing}")
    }
}

impl core::error::Error for PredicateIssue {}

impl From<LocationIssue> for PredicateIssue {
    fn from(issue: LocationIssue) -> Self {
        PredicateIssue::Location(issue)
    }
}
