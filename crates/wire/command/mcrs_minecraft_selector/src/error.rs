use core::fmt;
use mcrs_command_syntax::{Span, StringSpan};
use mcrs_minecraft_snbt::SnbtError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SelectorError {
    SelectorMissing,
    SelectorUnknown(char),
    EntityInvalid,
    OptionsUnknown(StringSpan),
    OptionsInapplicable(StringSpan),
    OptionsValueless(StringSpan),
    OptionsUnterminated,
    DistanceNegative,
    LevelNegative,
    LimitTooSmall,
    SortIrreversible(Span),
    ModeInvalid(Span),
    TypeInvalid(Span),
    RangeEmpty,
    RangeSwapped,
    Nbt(SnbtError),
    IdInvalid,
}

impl fmt::Display for SelectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SelectorError::SelectorMissing => "missing selector kind",
            SelectorError::SelectorUnknown(_) => "unknown selector kind",
            SelectorError::EntityInvalid => "invalid name or UUID",
            SelectorError::OptionsUnknown(_) => "unknown selector option",
            SelectorError::OptionsInapplicable(_) => "inapplicable selector option",
            SelectorError::OptionsValueless(_) => "selector option without a value",
            SelectorError::OptionsUnterminated => "unterminated selector options",
            SelectorError::DistanceNegative => "negative distance",
            SelectorError::LevelNegative => "negative level",
            SelectorError::LimitTooSmall => "limit below one",
            SelectorError::SortIrreversible(_) => "unknown sort order",
            SelectorError::ModeInvalid(_) => "unknown game mode",
            SelectorError::TypeInvalid(_) => "unknown entity type",
            SelectorError::RangeEmpty => "empty range",
            SelectorError::RangeSwapped => "swapped range",
            SelectorError::Nbt(_) => "invalid SNBT",
            SelectorError::IdInvalid => "invalid identifier",
        })
    }
}

impl core::error::Error for SelectorError {}
