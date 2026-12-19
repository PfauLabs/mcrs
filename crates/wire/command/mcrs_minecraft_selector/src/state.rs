use crate::criteria::{Criteria, Order, SelectorKind, Target};
use crate::error::SelectorError;
use crate::invertible::Invertible;
use crate::option_key::Key;
use mcrs_command_reader::Reader;
use mcrs_command_syntax::SyntaxError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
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
pub struct Stop {
    pub next: Next,
    pub cursor: usize,
}

pub struct State<'a> {
    pub(crate) target: Target<'a>,
    pub(crate) options: Option<usize>,
    pub(crate) criteria: Criteria,
    pub(crate) names: Invertible,
    pub(crate) modes: Invertible,
    pub(crate) teams: Invertible,
    pub(crate) types: Invertible,
    pub(crate) limit_set: bool,
    pub(crate) sort_set: bool,
    pub(crate) scores_set: bool,
    pub(crate) advancements_set: bool,
    pub(crate) stop: Stop,
}

impl Default for State<'_> {
    fn default() -> Self {
        Self {
            target: Target::Kind(SelectorKind::AllEntities),
            options: None,
            criteria: Criteria {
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
        }
    }
}

impl State<'_> {
    pub fn stop_at(&mut self, next: Next, cursor: usize) {
        self.stop = Stop { next, cursor };
    }

    #[must_use]
    pub fn stop(&self) -> Stop {
        self.stop
    }

    #[must_use]
    pub fn modes(&self) -> Invertible {
        self.modes
    }

    #[must_use]
    pub fn types(&self) -> Invertible {
        self.types
    }

    #[must_use]
    pub fn available(&self, key: Key) -> bool {
        let criteria = &self.criteria;
        match key {
            Key::Name => self.names != Invertible::Single,
            Key::GameMode => self.modes != Invertible::Single,
            Key::Team => self.teams != Invertible::Single,
            Key::Type => self.types != Invertible::Single,
            Key::Distance => criteria.distance.is_none(),
            Key::Level => criteria.level.is_none(),
            Key::X => criteria.origin[0].is_none(),
            Key::Y => criteria.origin[1].is_none(),
            Key::Z => criteria.origin[2].is_none(),
            Key::Dx => criteria.size[0].is_none(),
            Key::Dy => criteria.size[1].is_none(),
            Key::Dz => criteria.size[2].is_none(),
            Key::XRotation => criteria.x_rotation.is_none(),
            Key::YRotation => criteria.y_rotation.is_none(),
            Key::Limit => !criteria.current_entity && !self.limit_set,
            Key::Sort => !criteria.current_entity && !self.sort_set,
            Key::Scores => !self.scores_set,
            Key::Advancements => !self.advancements_set,
            Key::Tag | Key::Nbt | Key::Predicate => true,
        }
    }
}

pub(crate) type SelectorResult<T> = Result<T, SyntaxError<SelectorError>>;

pub(crate) fn error<T>(kind: SelectorError, position: usize) -> SelectorResult<T> {
    Err(SyntaxError::argument(kind, position))
}

pub(crate) fn rewind<T>(
    reader: &mut Reader<'_>,
    start: usize,
    kind: SelectorError,
) -> SelectorResult<T> {
    reader.set_cursor(start);
    error(kind, start)
}
