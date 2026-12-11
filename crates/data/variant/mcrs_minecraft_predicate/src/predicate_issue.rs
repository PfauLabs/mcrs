use core::fmt;

use mcrs_minecraft_location_predicate::LocationIssue;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PredicateIssue {
    Location(LocationIssue),
    UnloadedItemTags,
    UnloadedEnchantmentTags,
    UnloadedAttributeTags,
    UnnamedEntry,
    UnreadableComponent,
    UnreadableItemPredicate(Option<String>),
    UnreadableEntityPredicate(Option<String>),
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
            PredicateIssue::UnreadableItemPredicate(cause) => {
                f.write_str("the shape of the item predicate rejects its saved form")?;
                return with_cause(f, cause.as_deref());
            }
            PredicateIssue::UnreadableEntityPredicate(cause) => {
                f.write_str(
                    "the shape of the effects, components or predicates of the entity predicate rejects its saved form",
                )?;
                return with_cause(f, cause.as_deref());
            }
            PredicateIssue::UnloadedEntityTypeTags => "entity type tags",
            PredicateIssue::UnloadedEntityTypes => "entity type registry",
            PredicateIssue::UnloadedDamageTypeTags => "damage type tags",
        };
        write!(f, "the registry set has no {missing}")
    }
}

fn with_cause(f: &mut fmt::Formatter<'_>, cause: Option<&str>) -> fmt::Result {
    match cause {
        Some(cause) => write!(f, ": {cause}"),
        None => Ok(()),
    }
}

impl core::error::Error for PredicateIssue {}

impl From<LocationIssue> for PredicateIssue {
    fn from(issue: LocationIssue) -> Self {
        PredicateIssue::Location(issue)
    }
}
