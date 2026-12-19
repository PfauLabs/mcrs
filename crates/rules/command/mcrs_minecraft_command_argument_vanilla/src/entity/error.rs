use core::fmt;
use mcrs_minecraft_command::{
    ErrorText, ResourceError, identifier_text, snbt_text, span_text, string_text,
};
use mcrs_minecraft_selector::SelectorError;
use mcrs_minecraft_text::{IntoText, Text};

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum EntityError {
    SelectorNotAllowed,
    Selector(SelectorError),
    PlayerTooMany,
    EntityTooMany,
    PlayerEntities,
    Resource(ResourceError),
}

impl fmt::Display for EntityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            EntityError::SelectorNotAllowed => "selectors are not allowed",
            EntityError::Selector(error) => return fmt::Display::fmt(error, f),
            EntityError::PlayerTooMany => "more than one player",
            EntityError::EntityTooMany => "more than one entity",
            EntityError::PlayerEntities => "selector finds entities other than players",
            EntityError::Resource(error) => return fmt::Display::fmt(error, f),
        })
    }
}

impl core::error::Error for EntityError {}

impl From<ResourceError> for EntityError {
    fn from(error: ResourceError) -> Self {
        EntityError::Resource(error)
    }
}

impl From<SelectorError> for EntityError {
    fn from(error: SelectorError) -> Self {
        EntityError::Selector(error)
    }
}

impl ErrorText for EntityError {
    fn text(&self, input: &str) -> Text {
        match *self {
            EntityError::SelectorNotAllowed => {
                Text::translate("argument.entity.selector.not_allowed", vec![])
            }
            EntityError::Selector(error) => selector_text(input, error),
            EntityError::PlayerTooMany => Text::translate("argument.player.toomany", vec![]),
            EntityError::EntityTooMany => Text::translate("argument.entity.toomany", vec![]),
            EntityError::PlayerEntities => Text::translate("argument.player.entities", vec![]),
            EntityError::Resource(error) => error.text(input),
        }
    }
}

fn selector_text(input: &str, error: SelectorError) -> Text {
    use SelectorError::{
        DistanceNegative, EntityInvalid, IdInvalid, LevelNegative, LimitTooSmall, ModeInvalid, Nbt,
        OptionsInapplicable, OptionsUnknown, OptionsUnterminated, OptionsValueless, RangeEmpty,
        RangeSwapped, SelectorMissing, SelectorUnknown, SortIrreversible, TypeInvalid,
    };
    match error {
        SelectorMissing => Text::translate("argument.entity.selector.missing", vec![]),
        SelectorUnknown(kind) => Text::translate(
            "argument.entity.selector.unknown",
            vec![format!("@{kind}").into_text()],
        ),
        EntityInvalid => Text::translate("argument.entity.invalid", vec![]),
        OptionsUnknown(name) => Text::translate(
            "argument.entity.options.unknown",
            vec![string_text(input, name)],
        ),
        OptionsInapplicable(name) => Text::translate(
            "argument.entity.options.inapplicable",
            vec![string_text(input, name)],
        ),
        OptionsValueless(name) => Text::translate(
            "argument.entity.options.valueless",
            vec![string_text(input, name)],
        ),
        OptionsUnterminated => Text::translate("argument.entity.options.unterminated", vec![]),
        DistanceNegative => Text::translate("argument.entity.options.distance.negative", vec![]),
        LevelNegative => Text::translate("argument.entity.options.level.negative", vec![]),
        LimitTooSmall => Text::translate("argument.entity.options.limit.toosmall", vec![]),
        SortIrreversible(word) => Text::translate(
            "argument.entity.options.sort.irreversible",
            vec![span_text(input, word)],
        ),
        ModeInvalid(word) => Text::translate(
            "argument.entity.options.mode.invalid",
            vec![span_text(input, word)],
        ),
        TypeInvalid(id) => Text::translate(
            "argument.entity.options.type.invalid",
            vec![identifier_text(input, id)],
        ),
        RangeEmpty => Text::translate("argument.range.empty", vec![]),
        RangeSwapped => Text::translate("argument.range.swapped", vec![]),
        Nbt(error) => snbt_text(input, error),
        IdInvalid => ResourceError::IdInvalid.text(input),
    }
}
