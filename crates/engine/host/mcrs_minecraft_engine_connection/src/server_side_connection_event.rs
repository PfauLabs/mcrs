use bevy_ecs::entity::Entity;
use bevy_ecs::event::{EntityEvent, Event};
use mcrs_minecraft_engine_bus::DisconnectCause;
use mcrs_minecraft_engine_shared::GameProfile;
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
    pub packs: Vec<ResourcePackPush>,
}

#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct ResourcePackAnswered {
    pub entity: Entity,
    pub id: Uuid,
    pub status: ResourcePackStatus,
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
