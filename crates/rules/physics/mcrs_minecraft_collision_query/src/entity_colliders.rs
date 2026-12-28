use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::PushRow;
use mcrs_minecraft_collision_shape::Aabb;

pub trait EntityColliders {
    fn colliders(&self, query: Aabb, mover: EntityUuid, out: &mut Vec<EntityCollider>);

    fn neighbours(&self, of: &PushRow, out: &mut Vec<PushRow>);
}

pub trait Occupants {
    fn occupants(&self, query: Aabb, except: EntityUuid, out: &mut Vec<Aabb>);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityCollider {
    pub bounds: Aabb,
    pub id: EntityId,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoEntities;

impl EntityColliders for NoEntities {
    fn colliders(&self, _query: Aabb, _mover: EntityUuid, _out: &mut Vec<EntityCollider>) {}

    fn neighbours(&self, _of: &PushRow, _out: &mut Vec<PushRow>) {}
}

impl Occupants for NoEntities {
    fn occupants(&self, _query: Aabb, _except: EntityUuid, _out: &mut Vec<Aabb>) {}
}
