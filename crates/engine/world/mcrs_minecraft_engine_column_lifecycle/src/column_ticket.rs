use bevy_ecs::message::Message;
use bevy_ecs::schedule::SystemSet;
use mcrs_voxel::ColumnPos;

use crate::hot_ticket::HotTicket;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnTicket {
    Raise(ColumnPos),
    Lower(ColumnPos),
    Hold(HotTicket),
    Release(HotTicket),
    Move { from: HotTicket, to: HotTicket },
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnCoverage {
    Entered(ColumnPos),
    Left(ColumnPos),
    Unlit(ColumnPos),
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColumnTicketSet;
