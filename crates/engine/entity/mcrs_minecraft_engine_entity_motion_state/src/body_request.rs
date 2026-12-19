use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::Messages;
use bevy_ecs::schedule::SystemSet;
use glam::DVec3;
use mcrs_minecraft_entity_key::RequestOrder;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::Teleport;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BodyRequest {
    pub target: Entity,
    pub order: RequestOrder,
    pub write: BodyWrite,
    pub attempt: RequestAttempt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestAttempt {
    #[default]
    First,
    Waited,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyWrite {
    Position(DVec3),
    Velocity(DVec3),
    OnGround(bool),
    NoGravity(bool),
    Impulse(DVec3),
    Teleport(BodyTeleport),
    TeleportVelocity(BodyTeleport),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyTeleport {
    pub teleport: Teleport,
    pub rotation: OrientationState,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodySet {
    PacketRequests,
    Requests,
    ReceivedRequests,
}

pub fn retain_requests(
    messages: &mut Messages<BodyRequest>,
    kept: &mut Vec<BodyRequest>,
    mut keep: impl FnMut(&BodyRequest) -> bool,
) {
    kept.clear();
    kept.extend(messages.drain().filter(|request| keep(request)));
    messages.write_batch(kept.drain(..));
}
