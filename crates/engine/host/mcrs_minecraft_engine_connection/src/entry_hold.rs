use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[relationship(relationship_target = EntryHolds)]
pub struct HoldsEntry(pub Entity);

#[derive(Component, Debug)]
#[relationship_target(relationship = HoldsEntry, linked_spawn)]
pub struct EntryHolds(Vec<Entity>);
