use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Changed, Query, RemovedComponents, ResMut, Resource};
use mcrs_voxel::ColumnPos;

use crate::hot_ticket::HotTicket;

#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct LoadCentres(Vec<ColumnPos>);

impl LoadCentres {
    #[must_use]
    pub fn new(columns: Vec<ColumnPos>) -> Self {
        Self(columns)
    }

    #[must_use]
    pub fn columns(&self) -> &[ColumnPos] {
        &self.0
    }
}

pub(crate) fn load_centres_stale(
    moved: Query<(), Changed<HotTicket>>,
    mut released: RemovedComponents<HotTicket>,
) -> bool {
    let released = released.read().count() > 0;
    released || !moved.is_empty()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "collects the centres only when a hot ticket moves or goes"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
pub(crate) fn collect_load_centres(tickets: Query<&HotTicket>, mut centres: ResMut<LoadCentres>) {
    centres.set_if_neq(LoadCentres::new(
        tickets.iter().map(HotTicket::center).collect(),
    ));
}
