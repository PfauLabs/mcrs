use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemChangeTick;
use bevy_utils::Parallel;
use mcrs_minecraft_engine_entity_motion_state::Movers;

use crate::regrids::Regrids;
use crate::regrids::stepped_since;

#[derive(Resource, Default)]
pub(crate) struct MoverQueues(pub(crate) Parallel<Vec<Entity>>);

pub(crate) fn movers_pending(
    movers: Res<Movers>,
    regrids: Res<Regrids>,
    ticks: SystemChangeTick,
) -> bool {
    !movers.entities().is_empty() || stepped_since(&regrids, &ticks)
}

pub(crate) fn collect_movers(mut movers: ResMut<Movers>, mut queues: ResMut<MoverQueues>) {
    movers.replace(queues.0.iter_mut().flat_map(|queue| queue.drain(..)));
}
