use crate::CrowdCandidates;
use crate::Expired;
use crate::Gait;
use crate::pass_queue::PassQueue;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::StrayedBodies;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;

#[derive(Resource, Default)]
pub(crate) struct MoverQueues(pub(crate) PassQueue<Vec<Entity>>);

pub(crate) fn movers_listed(movers: Res<Movers>) -> bool {
    !movers.entities().is_empty()
}

pub(crate) fn clear_movers(mut movers: ResMut<Movers>) {
    movers.clear();
}

pub(crate) fn movers_queued(queues: Res<MoverQueues>) -> bool {
    !queues.0.is_empty()
}

pub(crate) fn collect_movers(mut movers: ResMut<Movers>, mut queues: ResMut<MoverQueues>) {
    movers.extend(queues.0.drain());
}

#[derive(Resource, Default)]
pub(crate) struct StrayQueues(pub(crate) PassQueue<Vec<Entity>>);

pub(crate) fn strays_queued(queues: Res<StrayQueues>) -> bool {
    !queues.0.is_empty()
}

pub(crate) fn collect_strays(mut strayed: ResMut<StrayedBodies>, mut queues: ResMut<StrayQueues>) {
    strayed.extend(queues.0.drain());
}

pub(crate) fn stray_spawned(spawned: On<Add<Gait>>, mut strayed: ResMut<StrayedBodies>) {
    strayed.insert(spawned.event().entity);
}

pub(crate) fn stray_rescaled(
    edited: On<AttributeEdit>,
    living: Query<(), With<Gait>>,
    mut strayed: ResMut<StrayedBodies>,
) {
    let entity = edited.target;
    if edited.reaches(Attribute::Scale) && living.contains(entity) {
        strayed.insert(entity);
    }
}

pub(crate) fn step_effects_pending(crowds: Res<CrowdCandidates>, expired: Res<Expired>) -> bool {
    !crowds.entries().is_empty()
        || !expired.entries().is_empty()
        || crowds.is_queued()
        || !expired.queues.is_empty()
}

pub(crate) fn collect_step_effects(
    mut crowds: ResMut<CrowdCandidates>,
    mut expired: ResMut<Expired>,
) {
    crowds.collect();
    expired.collect();
}
