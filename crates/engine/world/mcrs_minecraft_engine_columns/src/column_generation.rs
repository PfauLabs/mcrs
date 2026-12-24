use bevy_ecs::entity::Entity;
use mcrs_engine_cell::CellId;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_anvil::StoredColumn;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GenerationPin {
    View,
    Ticket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationWant {
    pub column: ColumnPos,
    pub pin: GenerationPin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WantKind {
    IfMissing,
    PinRaise,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnWant {
    pub column: ColumnPos,
    pub pin: GenerationPin,
    pub kind: WantKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationAsk {
    pub label: Entity,
    pub cell: CellId,
    pub column: ColumnPos,
    pub pin: GenerationPin,
    pub kind: WantKind,
}

#[derive(Clone, Debug)]
pub struct GenerationAnswer {
    pub column: ColumnPos,
    pub outcome: GenerationOutcome,
}

#[derive(Clone, Debug)]
pub enum GenerationOutcome {
    Generated(Box<StoredColumn>),
    Abandoned,
    Failed,
}
