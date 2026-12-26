use bevy_ecs::lifecycle::{Add, Discard};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Component, MessageWriter, Query};
use mcrs_voxel::ColumnPos;

use crate::column_ticket::ColumnTicket;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[component(storage = "SparseSet")]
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
        tickets.write(ColumnTicket::Move {
            from: *self,
            to: wanted,
        });
        *self = wanted;
    }

    pub(crate) fn columns(self) -> impl Iterator<Item = ColumnPos> {
        self.center.square(self.radius)
    }

    pub(crate) fn contains(self, column: ColumnPos) -> bool {
        self.center.chebyshev_distance(column) <= self.radius
    }
}

pub(crate) fn raise_hot_ticket(
    add: On<Add<HotTicket>>,
    held: Query<&HotTicket>,
    mut tickets: MessageWriter<ColumnTicket>,
) {
    if let Ok(ticket) = held.get(add.event().entity) {
        tickets.write(ColumnTicket::Hold(*ticket));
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
    tickets.write(ColumnTicket::Release(*ticket));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column_loading::ColumnLoading;
    use crate::column_ticket::ColumnCoverage;
    use crate::simulation::SectionSimulation;
    use crate::ticket::TicketPlugin;
    use bevy_app::{App, FixedUpdate};
    use bevy_ecs::message::{MessageCursor, Messages};
    use bevy_ecs::prelude::{Entity, In};
    use mcrs_minecraft_engine_section::SectionIndex;

    #[derive(Clone, Copy)]
    enum Act {
        Join(usize, i32),
        Move(usize, i32),
        Leave(usize),
    }

    #[derive(Debug, PartialEq)]
    struct Cost {
        messages: usize,
        entered: usize,
        left: usize,
    }

    fn area(x: i32) -> HotTicket {
        HotTicket::new(ColumnPos::new(x, 0), 1)
    }

    fn move_holder(
        In((holder, wanted)): In<(Entity, HotTicket)>,
        mut held: Query<&mut HotTicket>,
        mut tickets: MessageWriter<ColumnTicket>,
    ) {
        if let Ok(mut held) = held.get_mut(holder) {
            held.move_to(wanted, &mut tickets);
        }
    }

    #[test]
    fn holders_of_one_area_change_its_columns_once() {
        use Act::{Join, Leave, Move};

        let cost = |entered, left| Cost {
            messages: 1,
            entered,
            left,
        };
        let steps = [
            (Join(0, 0), cost(7 * 7, 0)),
            (Join(1, 0), cost(0, 0)),
            (Join(2, 1), cost(7, 0)),
            (Move(0, 1), cost(0, 0)),
            (Move(1, 1), cost(0, 7)),
            (Move(0, 0), cost(7, 0)),
            (Leave(0), cost(0, 7)),
            (Leave(1), cost(0, 0)),
            (Leave(2), cost(0, 7 * 7)),
        ];

        let mut app = App::new();
        app.add_plugins(TicketPlugin);
        let dim = app
            .world_mut()
            .spawn((
                ColumnLoading::bounded(0..=0),
                SectionSimulation::default(),
                SectionIndex::new(),
            ))
            .id();
        let mut holders = [Entity::PLACEHOLDER; 3];
        let mut tickets = MessageCursor::<ColumnTicket>::default();
        let mut coverage = MessageCursor::<ColumnCoverage>::default();

        for (step, (act, expected)) in steps.into_iter().enumerate() {
            let world = app.world_mut();
            match act {
                Join(holder, x) => holders[holder] = world.spawn(area(x)).id(),
                Move(holder, x) => world
                    .run_system_cached_with(move_holder, (holders[holder], area(x)))
                    .expect("the move runs"),
                Leave(holder) => assert!(world.despawn(holders[holder])),
            }
            world.run_schedule(FixedUpdate);

            let messages = tickets
                .read(world.resource::<Messages<ColumnTicket>>())
                .count();
            let mut changed = Cost {
                messages,
                entered: 0,
                left: 0,
            };
            for change in coverage.read(world.resource::<Messages<ColumnCoverage>>()) {
                match change {
                    ColumnCoverage::Entered(_) => changed.entered += 1,
                    ColumnCoverage::Left(_) => changed.left += 1,
                    ColumnCoverage::Unlit(_) => {}
                }
            }
            assert_eq!(changed, expected, "step {step}");
        }
        let loading = app.world().get::<ColumnLoading>(dim);
        assert!(loading.is_some_and(|loading| loading.loaded_columns().next().is_none()));
    }
}
