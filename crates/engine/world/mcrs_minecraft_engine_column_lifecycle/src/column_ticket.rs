use bevy_ecs::message::Message;
use bevy_ecs::schedule::SystemSet;
use mcrs_voxel::ColumnPos;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnTicket {
    Raise(ColumnPos),
    Lower(ColumnPos),
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnCoverage {
    Entered(ColumnPos),
    Left(ColumnPos),
    Unlit(ColumnPos),
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColumnTicketSet;
