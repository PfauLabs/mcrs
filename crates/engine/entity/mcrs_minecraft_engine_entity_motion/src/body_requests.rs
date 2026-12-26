use bevy_ecs::entity::Entity;
use bevy_ecs::entity::EntityHashMap;
use bevy_ecs::message::Messages;
use bevy_ecs::query::Has;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::InMut;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodyTeleport;
use mcrs_minecraft_engine_entity_motion_state::BodyWrite;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_entity_motion_state::RequestAttempt;
use mcrs_minecraft_engine_entity_motion_state::StrayedBodies;
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::apply_teleport;

use crate::Body;
use crate::Gait;
use crate::NoGravity;
use crate::Orientation;
use crate::Rest;
use crate::Still;

#[derive(Debug, Default)]
pub(crate) struct RequestBuffer {
    run: RequestRun<BodyRequest>,
    waiting: Vec<BodyRequest>,
}

type Targets<'w, 's> = Query<
    'w,
    's,
    Option<(
        &'static mut Body,
        Option<&'static mut NoGravity>,
        Option<&'static mut Rest>,
        Option<&'static mut Orientation>,
        Has<Still>,
        Has<Gait>,
    )>,
>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallPoint {
    Earlier,
    Last,
}

pub(crate) fn apply_body_requests(
    InMut(call_point): InMut<CallPoint>,
    mut messages: ResMut<Messages<BodyRequest>>,
    mut buffer: Local<RequestBuffer>,
    mut states: Targets,
    mut movers: ResMut<Movers>,
    mut strayed: ResMut<StrayedBodies>,
) {
    let RequestBuffer { run, waiting } = &mut *buffer;
    waiting.clear();
    for (target, group) in run.groups(messages.drain(), |request| request.target) {
        let Ok(state) = states.get_mut(target) else {
            continue;
        };
        let Some((mut body, mut no_gravity, rest, orientation, still, in_grid)) = state else {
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
        let mut turned = orientation.filter(|_| still);
        for request in group {
            let moves = matches!(
                request.write,
                BodyWrite::Position(_) | BodyWrite::Teleport(_)
            );
            if moves && in_grid {
                strayed.insert(target);
            }
            match request.write {
                BodyWrite::NoGravity(state) => {
                    if let Some(no_gravity) = &mut no_gravity {
                        no_gravity.set(state);
                    }
                }
                BodyWrite::Velocity(_) | BodyWrite::Impulse(_) | BodyWrite::TeleportVelocity(_)
                    if still => {}
                BodyWrite::Teleport(teleport) => {
                    let body = body.step();
                    let velocity = body.velocity;
                    let from = turned
                        .as_ref()
                        .map_or(teleport.rotation, |orientation| *orientation.state());
                    let rotation = teleported(
                        body,
                        &BodyTeleport {
                            rotation: from,
                            ..teleport
                        },
                    );
                    if still {
                        body.velocity = velocity;
                    }
                    if let Some(orientation) = &mut turned {
                        *orientation.step() =
                            OrientationState::facing(rotation.yaw, rotation.pitch);
                    }
                }
                write => {
                    let next = written(*body.state(), write);
                    *body.step() = next;
                }
            }
        }
        if let Some(mut rest) = rest {
            *rest.step() = RestState::Awake;
        }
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
        BodyWrite::Teleport(teleport) => {
            teleported(&mut body, &teleport);
        }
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

fn teleported(body: &mut BodyState, teleport: &BodyTeleport) -> OrientationState {
    let mut rotation = teleport.rotation;
    apply_teleport(body, &mut rotation, &teleport.teleport);
    rotation
}

pub(crate) fn movers_listed(movers: Res<Movers>) -> bool {
    !movers.entities().is_empty()
}

pub(crate) fn clear_movers(mut movers: ResMut<Movers>) {
    movers.clear();
}
