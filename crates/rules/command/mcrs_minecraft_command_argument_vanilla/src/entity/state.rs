use super::error::EntityError;
use super::invertible::Invertible;
use super::option_key::Key;
use super::selector::{Order, Selector, SelectorKind, Target};
use mcrs_command_reader::Reader;
use mcrs_command_syntax::SyntaxError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    NameOrSelector,
    Name,
    Kind,
    Open,
    Key,
    AfterValue,
    Sort,
    GameMode,
    Type,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) next: Next,
    pub(crate) cursor: usize,
}

pub(crate) struct State<'a> {
    pub(crate) selector: Selector<'a>,
    pub(crate) names: Invertible,
    pub(crate) modes: Invertible,
    pub(crate) teams: Invertible,
    pub(crate) types: Invertible,
    pub(crate) limit_set: bool,
    pub(crate) sort_set: bool,
    pub(crate) scores_set: bool,
    pub(crate) advancements_set: bool,
    pub(crate) stop: Stop,
    pub(crate) check_duplicates: bool,
}

impl<'a> State<'a> {
    pub(crate) fn new(input: &'a str) -> Self {
        Self {
            selector: Selector {
                target: Target::Kind(SelectorKind::AllEntities),
                max_results: None,
                includes_entities: true,
                world_limited: false,
                order: Order::Arbitrary,
                type_limit: None,
                current_entity: false,
                alive: false,
                origin: [None; 3],
                size: [None; 3],
                distance: None,
                level: None,
                x_rotation: None,
                y_rotation: None,
                input,
                options: None,
            },
            names: Invertible::None,
            modes: Invertible::None,
            teams: Invertible::None,
            types: Invertible::None,
            limit_set: false,
            sort_set: false,
            scores_set: false,
            advancements_set: false,
            stop: Stop {
                next: Next::NameOrSelector,
                cursor: 0,
            },
            check_duplicates: true,
        }
    }

    pub(crate) fn stop_at(&mut self, next: Next, cursor: usize) {
        self.stop = Stop { next, cursor };
    }

    pub(crate) fn available(&self, key: Key) -> bool {
        let selector = &self.selector;
        match key {
            Key::Name => self.names != Invertible::Single,
            Key::GameMode => self.modes != Invertible::Single,
            Key::Team => self.teams != Invertible::Single,
            Key::Type => self.types != Invertible::Single,
            Key::Distance => selector.distance.is_none(),
            Key::Level => selector.level.is_none(),
            Key::X => selector.origin[0].is_none(),
            Key::Y => selector.origin[1].is_none(),
            Key::Z => selector.origin[2].is_none(),
            Key::Dx => selector.size[0].is_none(),
            Key::Dy => selector.size[1].is_none(),
            Key::Dz => selector.size[2].is_none(),
            Key::XRotation => selector.x_rotation.is_none(),
            Key::YRotation => selector.y_rotation.is_none(),
            Key::Limit => !selector.current_entity && !self.limit_set,
            Key::Sort => !selector.current_entity && !self.sort_set,
            Key::Scores => !self.scores_set,
            Key::Advancements => !self.advancements_set,
            Key::Tag | Key::Nbt | Key::Predicate => true,
        }
    }
}

pub(crate) type SelectorResult<T> = Result<T, SyntaxError<EntityError>>;

pub(crate) fn error<T>(kind: EntityError, position: usize) -> SelectorResult<T> {
    Err(SyntaxError::argument(kind, position))
}

pub(crate) fn rewind<T>(
    reader: &mut Reader<'_>,
    start: usize,
    kind: EntityError,
) -> SelectorResult<T> {
    reader.set_cursor(start);
    error(kind, start)
}
