use bevy_ecs::entity::Entity;
use bevy_ecs::event::{EntityEvent, Event};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::common::{ResourcePackPush, ResourcePackStatus};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_text::Text;

#[derive(Clone, Debug, PartialEq)]
pub struct LoginRefusal {
    pub cause: DisconnectCause,
    pub reason: Text,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct Auth {
    pub entity: Entity,
    pub refusal: Option<LoginRefusal>,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct OfferResourcePacks {
    pub entity: Entity,
    pub packs: Vec<ResourcePackOffer>,
    pub awaited: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResourcePackOffer {
    pub priority: i32,
    pub pack: ResourcePackPush,
}

impl From<ResourcePackPush> for ResourcePackOffer {
    fn from(pack: ResourcePackPush) -> Self {
        Self { priority: 0, pack }
    }
}

#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct ResourcePackNotOffered {
    pub entity: Entity,
    pub id: Uuid,
    pub reason: NotOffered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOffered {
    Invalid,
    SameId,
    NoOpenStep,
}

#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct ResourcePackAnswered {
    pub entity: Entity,
    pub id: Uuid,
    pub status: ResourcePackStatus,
    pub state: ConnectionState,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct Login {
    pub entity: Entity,
    pub refusal: Option<LoginRefusal>,
}

#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct Join {
    pub entity: Entity,
}

#[derive(Event, Clone, Debug)]
pub struct Leave {
    pub profile: GameProfile,
}
