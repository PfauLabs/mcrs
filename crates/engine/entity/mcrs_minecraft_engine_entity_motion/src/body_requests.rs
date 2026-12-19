use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyTeleport;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::MotionState;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_motion_state::apply_teleport;

use crate::OrbPlacement;
use crate::OrbTarget;

#[derive(Debug, Default)]
pub(crate) struct RequestBuffer {
    run: RequestRun<BodyRequest>,
    waiting: Vec<BodyRequest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallPoint {
    Earlier,
    Last,
}

pub(crate) fn apply_early_body_requests(
    messages: ResMut<Messages<BodyRequest>>,
    buffer: Local<RequestBuffer>,
    states: Query<(Option<&mut MotionState>, Option<&OrbTarget>)>,
    movers: ResMut<Movers>,
) {
    apply_requests(CallPoint::Earlier, messages, buffer, states, movers);
}

pub(crate) fn apply_body_requests(
    messages: ResMut<Messages<BodyRequest>>,
    buffer: Local<RequestBuffer>,
    states: Query<(Option<&mut MotionState>, Option<&OrbTarget>)>,
    movers: ResMut<Movers>,
) {
    apply_requests(CallPoint::Last, messages, buffer, states, movers);
}

fn apply_requests(
    call_point: CallPoint,
    mut messages: ResMut<Messages<BodyRequest>>,
    mut buffer: Local<RequestBuffer>,
    mut states: Query<(Option<&mut MotionState>, Option<&OrbTarget>)>,
    mut movers: ResMut<Movers>,
) {
    let RequestBuffer { run, waiting } = &mut *buffer;
    waiting.clear();
    let key = |request: &BodyRequest| (request.target, request.order);
    for (target, group) in run.groups(messages.drain(), key) {
        let Ok((state, orb)) = states.get_mut(target) else {
            continue;
        };
        let Some(mut state) = state else {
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
        let state = &mut state.0;
        for request in group {
            apply(state, orb, request.write);
        }
        state.rest = RestState::Awake;
        movers.push(target);
    }
    messages.write_batch(waiting.drain(..));
}

fn apply(state: &mut EntityState, orb: Option<&OrbTarget>, write: BodyWrite) {
    match (write, orb) {
        (BodyWrite::NoGravity(no_gravity), _) => state.no_gravity = no_gravity,
        (BodyWrite::Teleport(teleport), Some(orb)) => {
            let current = OrbPlacement {
                position: state.body.position,
                ..OrbPlacement::default()
            };
            let base = orb.reference(current).position;
            let moved = teleported(base, state.body.velocity, &teleport);
            state.body.position = moved.position;
            state.body.velocity = moved.velocity;
        }
        (write, _) => state.body = pending_body(state.body, [write]),
    }
}

#[must_use]
pub fn pending_body(body: BodyState, writes: impl IntoIterator<Item = BodyWrite>) -> BodyState {
    writes.into_iter().fold(body, written)
}

fn written(mut body: BodyState, write: BodyWrite) -> BodyState {
    match write {
        BodyWrite::Position(position) => body.position = position,
        BodyWrite::Velocity(velocity) => body.velocity = velocity,
        BodyWrite::OnGround(on_ground) => body.flags.on_ground = on_ground,
        BodyWrite::NoGravity(_) => {}
        BodyWrite::Impulse(impulse) => body.velocity += impulse,
        BodyWrite::Teleport(teleport) => {
            let moved = teleported(body.position, body.velocity, &teleport);
            body.position = moved.position;
            body.velocity = moved.velocity;
        }
        BodyWrite::TeleportVelocity(teleport) => {
            body.velocity = teleported(body.position, body.velocity, &teleport).velocity;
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
        let body = pending_body(self.body(target, stored), [write]);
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

struct Teleported {
    position: DVec3,
    velocity: DVec3,
}

fn teleported(position: DVec3, velocity: DVec3, teleport: &BodyTeleport) -> Teleported {
    let mut moved = PlayerState::default();
    moved.body.position = position;
    moved.body.velocity = velocity;
    let mut rotation = teleport.rotation;
    apply_teleport(&mut moved, &mut rotation, &teleport.teleport);
    Teleported {
        position: moved.body.position,
        velocity: moved.body.velocity,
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
