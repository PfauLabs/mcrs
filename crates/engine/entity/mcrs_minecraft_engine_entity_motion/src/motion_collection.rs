use crate::CrowdCandidates;
use crate::Expired;
use crate::regrids::Regrids;
use crate::regrids::stepped_since;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemChangeTick;
use bevy_utils::Parallel;
use mcrs_minecraft_engine_entity_motion_state::Movers;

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

pub(crate) fn step_effects_pending(
    crowds: Res<CrowdCandidates>,
    expired: Res<Expired>,
    regrids: Res<Regrids>,
    ticks: SystemChangeTick,
) -> bool {
    !crowds.entries().is_empty() || !expired.entries().is_empty() || stepped_since(&regrids, &ticks)
}

pub(crate) fn collect_step_effects(
    mut crowds: ResMut<CrowdCandidates>,
    mut expired: ResMut<Expired>,
) {
    crowds.collect();
    expired.collect();
}
