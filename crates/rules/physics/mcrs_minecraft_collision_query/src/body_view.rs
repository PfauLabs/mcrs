use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::GridRow;
use mcrs_minecraft_collision_shape::Aabb;

pub trait BodyView {
    fn colliders(&self, query: Aabb, mover: EntityUuid, out: &mut Vec<EntityCollider>);

    fn neighbours(&self, of: &GridRow, out: &mut Vec<GridRow>);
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
pub struct NoBodies;

impl BodyView for NoBodies {
    fn colliders(&self, _query: Aabb, _mover: EntityUuid, _out: &mut Vec<EntityCollider>) {}

    fn neighbours(&self, _of: &GridRow, _out: &mut Vec<GridRow>) {}
}

impl Occupants for NoBodies {
    fn occupants(&self, _query: Aabb, _except: EntityUuid, _out: &mut Vec<Aabb>) {}
}
