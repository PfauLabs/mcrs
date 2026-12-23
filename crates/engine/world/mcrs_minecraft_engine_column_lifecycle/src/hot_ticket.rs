use bevy_ecs::lifecycle::{Add, Discard};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Component, MessageWriter, Query};
use mcrs_voxel::ColumnPos;

use crate::column_ticket::ColumnTicket;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotTicket {
    center: ColumnPos,
    radius: i32,
}

impl HotTicket {
    #[must_use]
    pub fn new(center: ColumnPos, radius: i32) -> Self {
        Self { center, radius }
    }

    #[must_use]
    pub fn reaching(self, radius: i32) -> Self {
        Self {
            radius: self.radius.max(radius),
            ..self
        }
    }

    pub(crate) fn center(&self) -> ColumnPos {
        self.center
    }

    pub fn move_to(&mut self, wanted: Self, tickets: &mut MessageWriter<ColumnTicket>) {
        wanted.moved_from(*self, tickets);
        *self = wanted;
    }

    fn columns(self) -> impl Iterator<Item = ColumnPos> {
        self.center.square(self.radius)
    }

    fn contains(self, column: ColumnPos) -> bool {
        self.center.chebyshev_distance(column) <= self.radius
    }

    fn moved_from(self, old: Self, tickets: &mut MessageWriter<ColumnTicket>) {
        let entered = self.columns().filter(|column| !old.contains(*column));
        tickets.write_batch(entered.map(ColumnTicket::Raise));
        let left = old.columns().filter(|column| !self.contains(*column));
        tickets.write_batch(left.map(ColumnTicket::Lower));
    }
}

pub(crate) fn raise_hot_ticket(
    add: On<Add<HotTicket>>,
    held: Query<&HotTicket>,
    mut tickets: MessageWriter<ColumnTicket>,
) {
    if let Ok(ticket) = held.get(add.event().entity) {
        tickets.write_batch(ticket.columns().map(ColumnTicket::Raise));
    }
}

pub(crate) fn release_hot_ticket(
    discard: On<Discard<HotTicket>>,
    held: Query<&HotTicket>,
    mut tickets: MessageWriter<ColumnTicket>,
) {
    let Ok(ticket) = held.get(discard.event().entity) else {
        return;
    };
    tickets.write_batch(ticket.columns().map(ColumnTicket::Lower));
}
