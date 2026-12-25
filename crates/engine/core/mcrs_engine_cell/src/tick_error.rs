use core::error::Error;
use core::fmt;

use bevy_ecs::entity::Entity;

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickError {
    Lent { cell: Entity },
}

impl fmt::Display for TickError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lent { cell } => write!(formatter, "the world of cell {cell} is lent out"),
        }
    }
}

impl Error for TickError {}
