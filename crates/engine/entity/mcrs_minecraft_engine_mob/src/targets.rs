use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::message::Message;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttackTarget(Option<EntityUuid>);

impl AttackTarget {
    #[must_use]
    pub const fn get(self) -> Option<EntityUuid> {
        self.0
    }

    pub(crate) const fn new(target: Option<EntityUuid>) -> Self {
        Self(target)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetCause {
    Goal,
    Alert,
    Anger,
    Plugin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedTarget {
    Any,
    Stored(Option<EntityUuid>),
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTargetRequest {
    pub mob: Entity,
    pub target: Option<EntityUuid>,
    pub expected: ExpectedTarget,
    pub cause: TargetCause,
}

#[derive(Event, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackTargetChange {
    pub mob: Entity,
    pub from: Option<EntityUuid>,
    pub to: Option<EntityUuid>,
    pub cause: TargetCause,
    pub cancelled: bool,
}
