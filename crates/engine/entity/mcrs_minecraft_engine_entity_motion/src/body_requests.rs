use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyTeleport;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_player_motion_state::apply_body_teleport;

use crate::Body;
use crate::NoGravity;
use crate::Rest;

#[derive(Debug, Default)]
pub(crate) struct RequestBuffer {
    run: RequestRun<BodyRequest>,
    waiting: Vec<BodyRequest>,
}

type Targets<'w, 's> =
    Query<'w, 's, Option<(&'static mut Body, &'static mut NoGravity, &'static mut Rest)>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallPoint {
    Earlier,
    Last,
}

pub(crate) fn apply_early_body_requests(
    messages: ResMut<Messages<BodyRequest>>,
    buffer: Local<RequestBuffer>,
    states: Targets,
    movers: ResMut<Movers>,
) {
    apply_requests(CallPoint::Earlier, messages, buffer, states, movers);
}

pub(crate) fn apply_body_requests(
    messages: ResMut<Messages<BodyRequest>>,
    buffer: Local<RequestBuffer>,
    states: Targets,
    movers: ResMut<Movers>,
) {
    apply_requests(CallPoint::Last, messages, buffer, states, movers);
}

fn apply_requests(
    call_point: CallPoint,
    mut messages: ResMut<Messages<BodyRequest>>,
    mut buffer: Local<RequestBuffer>,
    mut states: Targets,
    mut movers: ResMut<Movers>,
) {
    let RequestBuffer { run, waiting } = &mut *buffer;
    waiting.clear();
    let key = |request: &BodyRequest| (request.target, request.order);
    for (target, group) in run.groups(messages.drain(), key) {
        let Ok(state) = states.get_mut(target) else {
            continue;
        };
        let Some((mut body, mut no_gravity, mut rest)) = state else {
            match call_point {
                CallPoint::Earlier => waiting.extend(group.copied()),
                CallPoint::Last => waiting.extend(
                    group
                        .filter(|request| request.attempt == RequestAttempt::First)
                        .map(|request| BodyRequest {
                            attempt: RequestAttempt::Waited,
                            ..*request
                        }),
                ),
            }
            continue;
        };
        for request in group {
            match request.write {
                BodyWrite::NoGravity(state) => no_gravity.set(state),
                write => {
                    let next = written(*body.state(), write);
                    *body.step() = next;
                }
            }
        }
        *rest.step() = RestState::Awake;
        movers.push(target);
    }
    messages.write_batch(waiting.drain(..));
}

fn written(mut body: BodyState, write: BodyWrite) -> BodyState {
    match write {
        BodyWrite::Position(position) => body.position = position,
        BodyWrite::Velocity(velocity) => body.velocity = velocity,
        BodyWrite::OnGround(on_ground) => body.flags.on_ground = on_ground,
        BodyWrite::NoGravity(_) => {}
        BodyWrite::Impulse(impulse) => body.velocity += impulse,
        BodyWrite::Teleport(teleport) => teleported(&mut body, &teleport),
        BodyWrite::TeleportVelocity(teleport) => {
            let mut moved = body;
            teleported(&mut moved, &teleport);
            body.velocity = moved.velocity;
        }
    }
    body
}

#[derive(Resource, Debug, Default)]
pub struct PendingBodies(EntityHashMap<BodyState>);

impl PendingBodies {
    #[must_use]
    pub fn body(&self, target: Entity, stored: BodyState) -> BodyState {
        self.0.get(&target).copied().unwrap_or(stored)
    }

    pub fn push(&mut self, target: Entity, stored: BodyState, write: BodyWrite) {
        let body = written(self.body(target, stored), write);
        self.0.insert(target, body);
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub(crate) fn bodies_pending(pending: Res<PendingBodies>) -> bool {
    !pending.is_empty()
}

pub(crate) fn clear_pending_bodies(mut pending: ResMut<PendingBodies>) {
    pending.0.clear();
}

fn teleported(body: &mut BodyState, teleport: &BodyTeleport) {
    let mut rotation = teleport.rotation;
    apply_body_teleport(body, &mut rotation, &teleport.teleport);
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
