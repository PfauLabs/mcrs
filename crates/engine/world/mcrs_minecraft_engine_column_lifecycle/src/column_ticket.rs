use bevy_ecs::message::Message;
use bevy_ecs::schedule::SystemSet;
use mcrs_voxel::ColumnPos;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnTicket {
    pub column: ColumnPos,
    pub change: TicketChange,
}

impl ColumnTicket {
    #[must_use]
    pub fn raise(column: ColumnPos) -> Self {
        Self {
            column,
            change: TicketChange::Raise,
        }
    }

    #[must_use]
    pub fn lower(column: ColumnPos) -> Self {
        Self {
            column,
            change: TicketChange::Lower,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketChange {
    Raise,
    Lower,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnCoverage {
    pub column: ColumnPos,
    pub change: CoverageChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverageChange {
    Entered,
    Left,
    Unlit,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColumnTicketSet;
