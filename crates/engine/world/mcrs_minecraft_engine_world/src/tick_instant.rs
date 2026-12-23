use bevy_ecs::resource::Resource;
use std::time::Instant;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickInstant(pub Instant);
