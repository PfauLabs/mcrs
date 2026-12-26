use core::error::Error;
use core::fmt;

use bevy_ecs::entity::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellHeld {
    pub cell: Entity,
}

impl fmt::Display for CellHeld {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the label {} already has a world", self.cell)
    }
}

impl Error for CellHeld {}
