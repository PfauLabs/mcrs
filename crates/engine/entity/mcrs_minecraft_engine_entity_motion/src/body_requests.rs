use bevy_ecs::message::Messages;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_entity_tick::Rest;

pub(crate) fn has_body_requests(messages: Option<Res<Messages<BodyRequest>>>) -> bool {
    messages.is_some_and(|messages| !messages.is_empty())
}

pub(crate) fn apply_body_requests(
    mut messages: ResMut<Messages<BodyRequest>>,
    mut run: Local<Vec<BodyRequest>>,
    mut states: Query<&mut MotionState>,
    mut movers: ResMut<Movers>,
) {
    run.clear();
    run.extend(messages.drain());
    run.sort_by_key(|request| (request.target, request.order));
    for group in run.chunk_by(|left, right| left.target == right.target) {
        let Some(target) = group.first().map(|request| request.target) else {
            continue;
        };
        let Ok(mut state) = states.get_mut(target) else {
            continue;
        };
        let state = &mut state.0;
        for request in group {
            match request.write {
                BodyWrite::Impulse(impulse) => state.body.velocity += impulse,
            }
        }
        state.rest = Rest::Awake;
        movers.push(target);
    }
}

pub(crate) fn movers_listed(movers: Res<Movers>) -> bool {
    !movers.entities().is_empty()
}

pub(crate) fn clear_movers(mut movers: ResMut<Movers>) {
    movers.clear();
}

pub(crate) fn sort_movers(mut movers: ResMut<Movers>) {
    movers.sort();
}
