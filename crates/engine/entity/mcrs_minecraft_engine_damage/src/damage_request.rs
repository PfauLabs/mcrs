use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;

use crate::crowd_count::CrowdCount;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DamageRequest {
    pub target: HitTarget,
    pub hit: Hit,
    pub writer: WriterKey,
    pub tick: u64,
    pub sequence: u32,
    pub(crate) crowd: Option<CrowdCount>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitTarget {
    pub entity: Entity,
    pub key: EntityUuid,
    pub position: DVec3,
}
