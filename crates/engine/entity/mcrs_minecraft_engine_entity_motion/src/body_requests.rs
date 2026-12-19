use bevy_ecs::message::Messages;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_tick::RestState;

pub(crate) fn apply_body_requests(
    mut messages: ResMut<Messages<BodyRequest>>,
    mut run: Local<RequestRun<BodyRequest>>,
    mut states: Query<&mut MotionState>,
    mut movers: ResMut<Movers>,
) {
    for (target, group) in run.groups(messages.drain(), |request| (request.target, request.order)) {
        let Ok(mut state) = states.get_mut(target) else {
            continue;
        };
        let state = &mut state.0;
        for request in group {
            match request.write {
                BodyWrite::Impulse(impulse) => state.body.velocity += impulse,
            }
        }
        state.rest = RestState::Awake;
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
