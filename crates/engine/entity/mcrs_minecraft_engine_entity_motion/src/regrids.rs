use bevy_ecs::change_detection::Tick;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemChangeTick;
use bevy_utils::Parallel;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_engine_entity_motion_state::GridSlot;

use crate::tile_edits::TileEdits;

#[derive(Resource, Default)]
pub(crate) struct Regrids {
    pub(crate) queues: Parallel<TileEdits>,
    pub(crate) stepped: Tick,
    pub(crate) departures: Vec<GridRow>,
}

pub(crate) fn stepped_since(regrids: &Regrids, ticks: &SystemChangeTick) -> bool {
    regrids
        .stepped
        .is_newer_than(ticks.last_run(), ticks.this_run())
}

pub(crate) fn leave_grid(
    removed: On<Remove<GridSlot>>,
    slots: Query<&GridSlot>,
    mut regrids: ResMut<Regrids>,
) {
    if let Ok(GridSlot(Some(row))) = slots.get(removed.entity) {
        regrids.departures.push(*row);
    }
}
