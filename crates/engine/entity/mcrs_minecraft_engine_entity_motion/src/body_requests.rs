use bevy_ecs::change_detection::DetectChangesMut;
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
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_tick::EntityState;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_motion_state::apply_teleport;

use crate::OrbPlacement;
use crate::OrbTarget;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WaitingBodyRequests(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Attempt {
    First,
    Last,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    request: BodyRequest,
    attempt: Attempt,
}

#[derive(Debug, Default)]
pub(crate) struct RequestBuffer {
    run: RequestRun<Pending>,
    waiting: Vec<BodyRequest>,
    next: Vec<BodyRequest>,
}

pub(crate) fn apply_body_requests(
    mut messages: ResMut<Messages<BodyRequest>>,
    mut buffer: Local<RequestBuffer>,
    mut waiting_total: ResMut<WaitingBodyRequests>,
    mut states: Query<(Option<&mut MotionState>, Option<&OrbTarget>)>,
    mut movers: ResMut<Movers>,
) {
    let RequestBuffer { run, waiting, next } = &mut *buffer;
    let waited = waiting.len();
    next.clear();
    let retried = waiting.drain(..).map(|request| Pending {
        request,
        attempt: Attempt::Last,
    });
    let fresh = messages.drain().map(|request| Pending {
        request,
        attempt: Attempt::First,
    });
    let key = |pending: &Pending| (pending.request.target, pending.request.order);
    for (target, group) in run.groups(retried.chain(fresh), key) {
        let Ok((state, orb)) = states.get_mut(target) else {
            continue;
        };
        let Some(mut state) = state else {
            next.extend(
                group
                    .filter(|pending| pending.attempt == Attempt::First)
                    .map(|pending| pending.request),
            );
            continue;
        };
        let state = &mut state.0;
        for pending in group {
            apply(state, orb, pending.request.write);
        }
        state.rest = RestState::Awake;
        movers.push(target);
    }
    core::mem::swap(waiting, next);
    let total = waiting_total
        .0
        .saturating_sub(waited)
        .saturating_add(waiting.len());
    waiting_total.set_if_neq(WaitingBodyRequests(total));
}

fn apply(state: &mut EntityState, orb: Option<&OrbTarget>, write: BodyWrite) {
    match write {
        BodyWrite::Position(position) => state.body.position = position,
        BodyWrite::Velocity(velocity) => state.body.velocity = velocity,
        BodyWrite::OnGround(on_ground) => state.body.flags.on_ground = on_ground,
        BodyWrite::NoGravity(no_gravity) => state.no_gravity = no_gravity,
        BodyWrite::Impulse(impulse) => state.body.velocity += impulse,
        BodyWrite::Teleport(teleport) => {
            let current = OrbPlacement {
                position: state.body.position,
                ..OrbPlacement::default()
            };
            let base = orb.map_or(current, |orb| orb.reference(current)).position;
            let moved = teleported(base, state.body.velocity, &teleport);
            state.body.position = moved.position;
            state.body.velocity = moved.velocity;
        }
        BodyWrite::TeleportVelocity(teleport) => {
            state.body.velocity =
                teleported(state.body.position, state.body.velocity, &teleport).velocity;
        }
    }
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

pub(crate) fn body_requests_pending(
    messages: Res<Messages<BodyRequest>>,
    waiting: Res<WaitingBodyRequests>,
) -> bool {
    !messages.is_empty() || waiting.0 > 0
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
