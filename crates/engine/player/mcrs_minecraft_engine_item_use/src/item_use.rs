use bevy_ecs::entity::Entity;
use bevy_ecs::event::{EntityEvent, Event};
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
    pub target: Option<UseTarget>,
    pub rotation: Rotation,
    pub held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UseTarget {
    Entity(UsedEntity),
    Block(UsedBlock),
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
    Rate,
    Sequence,
    Look,
    Target,
    Reach,
    EmptyHand,
    Spectator,
    Cooldown,
}

#[derive(Event, Debug)]
pub struct UseItemCheck {
    request: ItemUse,
    claim: Option<Claim>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    Done,
    Lasting(Entity),
}

impl UseItemCheck {
    pub(crate) const fn new(request: ItemUse) -> Self {
        Self {
            request,
            claim: None,
        }
    }

    #[must_use]
    pub const fn request(&self) -> &ItemUse {
        &self.request
    }

    #[must_use]
    pub const fn claim(&mut self) -> bool {
        self.answer(Claim::Done)
    }

    #[must_use]
    pub const fn start(&mut self) -> bool {
        match self.request.stack {
            Some(stack) => self.answer(Claim::Lasting(stack)),
            None => false,
        }
    }

    const fn answer(&mut self, claim: Claim) -> bool {
        let open = self.claim.is_none();
        if open {
            self.claim = Some(claim);
        }
        open
    }

    pub(crate) const fn claimed(&self) -> Option<Claim> {
        self.claim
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
