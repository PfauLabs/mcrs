use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::lifecycle::{Add, Discard};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{
    Changed, Commands, Component, Entity, Or, Query, Res, Single, With, Without,
};
use mcrs_minecraft_engine_column_lifecycle as column_lifecycle;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnLoading, OwnedColumns, SimulationArea, SimulationDistance,
};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_session::{Owner, PlayerViewDistance};
use mcrs_voxel::{ColumnPos, SectionPos};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotTicket {
    pub(crate) center: ColumnPos,
    pub(crate) radius: i32,
    pub simulation: SimulationArea,
}

impl HotTicket {
    fn columns(self) -> impl Iterator<Item = ColumnPos> {
        self.center.square(self.radius)
    }

    fn contains(self, column: ColumnPos) -> bool {
        self.center.chebyshev_distance(column) <= self.radius
    }

    fn moved_from(self, old: Self, loading: &mut ColumnLoading, owned: Option<&OwnedColumns>) {
        let entered = self.columns().filter(|column| !old.contains(*column));
        shift(entered, loading, owned, Change::Raise);
        let left = old.columns().filter(|column| !self.contains(*column));
        shift(left, loading, owned, Change::Lower);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Raise,
    Lower,
}

fn shift(
    columns: impl Iterator<Item = ColumnPos>,
    loading: &mut ColumnLoading,
    owned: Option<&OwnedColumns>,
    change: Change,
) {
    for column in columns.filter(|column| column_lifecycle::reaches(owned, *column)) {
        match change {
            Change::Raise => loading.add_ticket(column),
            Change::Lower => loading.remove_ticket(column),
        }
    }
}

pub(crate) fn hot_tickets_stale(
    distance: Res<SimulationDistance>,
    players: Query<
        (),
        (
            With<Player>,
            Or<(
                Changed<Transform>,
                Changed<PlayerViewDistance>,
                Changed<Owner>,
                Changed<HotTicket>,
                Without<HotTicket>,
            )>,
        ),
    >,
) -> bool {
    distance.is_changed() || !players.is_empty()
}

pub(crate) fn track_hot_tickets(
    distance: Res<SimulationDistance>,
    owned: Option<Res<OwnedColumns>>,
    mut players: Query<
        (
            Entity,
            &Transform,
            Option<&PlayerViewDistance>,
            Option<&mut HotTicket>,
        ),
        (With<Player>, With<Owner>),
    >,
    mut loading: Single<&mut ColumnLoading>,
    mut commands: Commands,
) {
    let owned = owned.as_deref();
    let simulated = i32::from(distance.horizontal).saturating_add(1);
    for (player, transform, view, held) in &mut players {
        let viewed = view.map_or(simulated, |view| i32::from(view.distance).saturating_add(1));
        let wanted = HotTicket {
            center: ColumnPos::from(transform.translation),
            radius: simulated.min(viewed),
            simulation: SimulationArea::around(SectionPos::from(transform.translation), *distance),
        };
        let Some(mut held) = held else {
            commands.entity(player).try_insert(wanted);
            continue;
        };
        let old = *held;
        if old == wanted {
            continue;
        }
        wanted.moved_from(old, &mut loading, owned);
        held.set_if_neq(wanted);
    }
}

pub(crate) fn raise_hot_ticket(
    add: On<Add<HotTicket>>,
    held: Query<&HotTicket>,
    owned: Option<Res<OwnedColumns>>,
    mut loading: Single<&mut ColumnLoading>,
) {
    if let Ok(ticket) = held.get(add.event().entity) {
        shift(
            ticket.columns(),
            &mut loading,
            owned.as_deref(),
            Change::Raise,
        );
    }
}

pub(crate) fn release_hot_ticket(
    discard: On<Discard<HotTicket>>,
    held: Query<&HotTicket>,
    owned: Option<Res<OwnedColumns>>,
    mut loading: Single<&mut ColumnLoading>,
) {
    let Ok(ticket) = held.get(discard.event().entity) else {
        return;
    };
    shift(
        ticket.columns(),
        &mut loading,
        owned.as_deref(),
        Change::Lower,
    );
}
