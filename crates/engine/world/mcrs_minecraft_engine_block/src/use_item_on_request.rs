use bevy_ecs::entity::Entity;
use bevy_ecs::event::{EntityEvent, Event};
use bevy_ecs::message::Message;
use bevy_math::Vec3;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_voxel::BlockPos;

#[derive(Message, EntityEvent, Clone, Copy, Debug)]
pub struct UseItemOnRequest {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub block_pos: BlockPos,
    pub face: Direction,
    pub cursor: Vec3,
    pub sequence: VarInt,
    pub(crate) state: UseItemOnState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseItemOnState {
    Open,
    Refused(UseRefusal),
    Claimed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseRefusal {
    Invalid,
    Height,
    Teleport,
}

#[derive(Event, Debug)]
pub struct UseItemOnCheck {
    request: UseItemOnRequest,
}

impl UseItemOnRequest {
    #[must_use]
    pub fn state(&self) -> UseItemOnState {
        self.state
    }
}

impl UseItemOnCheck {
    pub(crate) fn new(request: UseItemOnRequest) -> Self {
        Self { request }
    }

    #[must_use]
    pub fn request(&self) -> &UseItemOnRequest {
        &self.request
    }

    #[must_use]
    pub fn claim(&mut self) -> bool {
        let open = self.request.state == UseItemOnState::Open;
        if open {
            self.request.state = UseItemOnState::Claimed;
        }
        open
    }
}
