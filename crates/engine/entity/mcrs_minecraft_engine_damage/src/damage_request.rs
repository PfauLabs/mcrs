use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;

use crate::crowd_count::CrowdCount;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DamageRequest {
    pub target: HitTarget,
    pub hit: Hit,
    pub origin: HitOrigin,
    pub key: HitKey,
    pub follows: Option<HitKey>,
    pub(crate) crowd: Option<CrowdCount>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitOrigin {
    Attack {
        attacker: Entity,
        weapon: Option<Entity>,
    },
    Reaction,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitKey {
    pub(crate) list: HitList,
    pub writer: WriterKey,
    pub sequence: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HitList {
    #[default]
    Tick,
    Command,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitTarget {
    pub entity: Entity,
    pub key: EntityUuid,
    pub position: DVec3,
}
