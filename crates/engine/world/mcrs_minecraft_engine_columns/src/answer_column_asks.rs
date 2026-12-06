use bevy_ecs::prelude::{Added, Query, Res, ResMut};
use mcrs_minecraft_engine_world::owned_columns::OwnedColumns;
use mcrs_minecraft_engine_world::world::lifecycle::column_loading::ColumnLoading;
use mcrs_minecraft_engine_world::world::storage::column::{ColumnIndex, ColumnPosComponent};

use crate::column_asks::{ColumnHold, Hold, OwnerReply};
use crate::column_snapshot::ColumnSnapshots;
use crate::column_store::ColumnStoreLink;

pub(crate) fn column_asks_pending(
    store: Res<ColumnStoreLink>,
    spawned: Query<(), Added<ColumnPosComponent>>,
) -> bool {
    store.has_asks() || !spawned.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "a snapshot is boxed only for a column that another cell asks for, and it moves into the answer mail"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(4))]
pub(crate) fn answer_column_asks(
    mut store: ResMut<ColumnStoreLink>,
    owned: Res<OwnedColumns>,
    dims: Query<(&ColumnLoading, &ColumnIndex)>,
    snapshots: ColumnSnapshots,
    spawned: Query<&ColumnPosComponent, Added<ColumnPosComponent>>,
) {
    for &ColumnPosComponent(column) in &spawned {
        if owned.owns(column) {
            store.report(ColumnHold {
                column,
                hold: Hold::Hot,
            });
        }
    }
    let dim = dims.iter().next();
    store.answer_asks(|column| {
        let Some((_, index)) = dim.filter(|(loading, _)| loading.is_column_loaded(column)) else {
            return Some(OwnerReply::NotHeld);
        };
        let slot = index.get(&column)?;
        snapshots
            .take_unlit(slot.entity)
            .map(|stored| OwnerReply::Snapshot(Box::new(stored)))
    });
}
