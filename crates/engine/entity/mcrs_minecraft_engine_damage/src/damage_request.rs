use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_entity_key::WriterKey;

use crate::crowd_count::CrowdCount;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DamageRequest {
    pub target: Entity,
    pub position: DVec3,
    pub hit: Hit,
    pub writer: WriterKey,
    pub tick: u64,
    pub sequence: u32,
    pub(crate) crowd: Option<CrowdCount>,
}
