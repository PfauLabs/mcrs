use bevy_ecs::entity::Entity;
use bevy_ecs::event::{EntityEvent, Event};
use bevy_ecs::message::Message;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemUse {
    pub entity: Entity,
    pub hand: Hand,
    pub target: Option<UsedEntity>,
    pub rotation: Rotation,
    pub held: bool,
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
    Look,
    Spectator,
    Cooldown,
    Target,
    Reach,
}

#[derive(Event, Debug)]
pub struct UseItemCheck {
    request: ItemUse,
    claimed: bool,
}

impl UseItemCheck {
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
        let open = !self.claimed;
        self.claimed = true;
        open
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
