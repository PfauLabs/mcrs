use bevy_ecs::entity::{ContainsEntity, Entity};
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::Message;
use glam::{DVec3, Vec3};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemUse {
    pub entity: Entity,
    pub hand: Hand,
    pub stack: Option<Entity>,
    pub step: UseStep,
    pub rotation: Rotation,
    pub held: bool,
}

impl ContainsEntity for ItemUse {
    fn entity(&self) -> Entity {
        self.entity
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseStep {
    Entity(UsedEntity),
    Block(UsedBlock),
    Item,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UsedBlock {
    pub pos: BlockPos,
    pub face: Direction,
    pub cursor: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UsedEntity {
    pub entity: Entity,
    pub point: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseItemState {
    Open,
    Refused(UseItemRefusal),
    Claimed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum UseItemRefusal {
    Sequence,
    Look,
    Target,
    Reach,
    Height,
    Teleport,
    Rate,
    EmptyHand,
    Spectator,
    Cooldown,
    Denied,
}

#[derive(EntityEvent, Debug)]
pub struct UseItemCheck {
    #[event_target]
    request: ItemUse,
    denied: bool,
}

impl UseItemCheck {
    pub(crate) const fn new(request: ItemUse) -> Self {
        Self {
            request,
            denied: false,
        }
    }

    #[must_use]
    pub const fn request(&self) -> &ItemUse {
        &self.request
    }

    pub const fn deny(&mut self) {
        self.denied = true;
    }

    pub(crate) const fn is_denied(&self) -> bool {
        self.denied
    }
}

#[derive(EntityEvent, Debug)]
pub struct UseItemClaim {
    #[event_target]
    request: ItemUse,
    claimed: bool,
}

impl UseItemClaim {
    pub(crate) const fn new(request: ItemUse) -> Self {
        Self {
            request,
            claimed: false,
        }
    }

    #[must_use]
    pub const fn request(&self) -> &ItemUse {
        &self.request
    }

    #[must_use]
    pub const fn claim(&mut self) -> bool {
        let first = !self.claimed;
        self.claimed = true;
        first
    }

    pub(crate) const fn is_claimed(&self) -> bool {
        self.claimed
    }
}

#[derive(EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct UseEntityRequest {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub target: UsedEntity,
    pub held: bool,
    pub(crate) state: UseItemState,
}

impl UseEntityRequest {
    #[must_use]
    pub const fn state(&self) -> UseItemState {
        self.state
    }
}

#[derive(Message, EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct UseItemOnRequest {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub target: UsedBlock,
    pub held: bool,
    pub sequence: VarInt,
    pub(crate) state: UseItemState,
}

impl UseItemOnRequest {
    #[must_use]
    pub const fn state(&self) -> UseItemState {
        self.state
    }
}

#[derive(Message, EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct UseItemRequest {
    #[event_target]
    pub entity: Entity,
    pub hand: Hand,
    pub rotation: Rotation,
    pub held: bool,
    pub sequence: VarInt,
    pub(crate) state: UseItemState,
}

impl UseItemRequest {
    #[must_use]
    pub const fn state(&self) -> UseItemState {
        self.state
    }
}
