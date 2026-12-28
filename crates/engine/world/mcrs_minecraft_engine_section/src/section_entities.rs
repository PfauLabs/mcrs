use bevy_derive::Deref;
use bevy_ecs::prelude::{Component, Entity};

#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = SectionEntities)]
pub struct InSection(pub Entity);

#[derive(Component, Debug, Default, Deref)]
#[relationship_target(relationship = InSection)]
pub struct SectionEntities(Vec<Entity>);
