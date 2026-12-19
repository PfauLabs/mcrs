use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use bevy_ecs::message::Messages;
use bevy_ecs::schedule::SystemSet;
use glam::DVec3;
use mcrs_minecraft_entity_key::RequestOrder;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BodyRequest {
    pub target: Entity,
    pub order: RequestOrder,
    pub write: BodyWrite,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyWrite {
    Impulse(DVec3),
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodySet {
    PacketRequests,
    Requests,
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
