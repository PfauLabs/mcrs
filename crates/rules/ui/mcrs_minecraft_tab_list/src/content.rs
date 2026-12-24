use alloc::vec::Vec;
use core::error::Error;
use core::fmt;
use core::ops::Range;

use hashbrown::HashSet;
use uuid::Uuid;

use crate::look::Look;

pub(crate) const MAX_COLUMNS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Everyone,
    Only(Uuid),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowEntry {
    #[default]
    Body,
    Made,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerRow {
    pub player: Uuid,
    pub entry: RowEntry,
    pub order: i32,
    pub hidden: bool,
    pub look: Look,
}

#[derive(Clone, Debug)]
pub(crate) enum PlaceRows {
    Text(Look),
    Players(Range<usize>),
}

#[derive(Clone, Debug)]
pub(crate) struct Place {
    pub(crate) id: PlaceId,
    pub(crate) audience: Audience,
    pub(crate) rows: PlaceRows,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum Shape {
    #[default]
    Run,
    Columns,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ColumnStart {
    pub(crate) place: usize,
    pub(crate) blank: Look,
}

#[derive(Clone, Debug, Default)]
pub struct TabContent {
    pub(crate) shape: Shape,
    pub(crate) column_starts: Vec<ColumnStart>,
    pub(crate) places: Vec<Place>,
    pub(crate) players: Vec<PlayerRow>,
    ids: HashSet<PlaceId>,
}

impl TabContent {
    pub fn run(&mut self) -> PlaceWriter<'_> {
        self.restart(Shape::Run);
        PlaceWriter { content: self }
    }

    pub fn columns(&mut self) -> ColumnWriter<'_> {
        self.restart(Shape::Columns);
        ColumnWriter { content: self }
    }

    fn restart(&mut self, shape: Shape) {
        self.shape = shape;
        self.column_starts.clear();
        self.places.clear();
        self.players.clear();
        self.ids.clear();
    }

    pub(crate) fn players_of(&self, range: &Range<usize>) -> &[PlayerRow] {
        self.players.get(range.clone()).unwrap_or_default()
    }
}

#[derive(Debug)]
pub struct ColumnWriter<'a> {
    content: &'a mut TabContent,
}

impl ColumnWriter<'_> {
    pub fn column(&mut self, blank: Look) -> Result<PlaceWriter<'_>, TooManyColumns> {
        if self.content.column_starts.len() == MAX_COLUMNS {
            return Err(TooManyColumns);
        }
        self.content.column_starts.push(ColumnStart {
            place: self.content.places.len(),
            blank,
        });
        Ok(PlaceWriter {
            content: self.content,
        })
    }
}

#[derive(Debug)]
pub struct PlaceWriter<'a> {
    content: &'a mut TabContent,
}

impl PlaceWriter<'_> {
    pub fn text(
        &mut self,
        id: PlaceId,
        audience: Audience,
        look: Look,
    ) -> Result<(), DuplicatePlace> {
        self.place(id, audience, PlaceRows::Text(look))
    }

    pub fn players(
        &mut self,
        id: PlaceId,
        audience: Audience,
        rows: impl IntoIterator<Item = PlayerRow>,
    ) -> Result<(), PlayersError> {
        let start = self.content.players.len();
        self.content.players.extend(rows);
        let range = start..self.content.players.len();
        let placed = if self
            .content
            .players_of(&range)
            .is_sorted_by(|upper, lower| upper.order >= lower.order)
        {
            self.place(id, audience, PlaceRows::Players(range))
                .map_err(PlayersError::DuplicatePlace)
        } else {
            Err(PlayersError::Unsorted(id))
        };
        if placed.is_err() {
            self.content.players.truncate(start);
        }
        placed
    }

    fn place(
        &mut self,
        id: PlaceId,
        audience: Audience,
        rows: PlaceRows,
    ) -> Result<(), DuplicatePlace> {
        if !self.content.ids.insert(id) {
            return Err(DuplicatePlace(id));
        }
        self.content.places.push(Place { id, audience, rows });
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyColumns;

impl fmt::Display for TooManyColumns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a tab list has at most {MAX_COLUMNS} columns")
    }
}

impl Error for TooManyColumns {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicatePlace(pub PlaceId);

impl fmt::Display for DuplicatePlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the place {} is in the tab list twice", self.0.0)
    }
}

impl Error for DuplicatePlace {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayersError {
    DuplicatePlace(DuplicatePlace),
    Unsorted(PlaceId),
}

impl fmt::Display for PlayersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicatePlace(duplicate) => duplicate.fmt(f),
            Self::Unsorted(id) => write!(
                f,
                "a player of the place {} is below a player with a smaller order",
                id.0
            ),
        }
    }
}

impl Error for PlayersError {}
