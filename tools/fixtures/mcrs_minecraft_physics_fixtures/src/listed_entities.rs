use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::GridRow;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedEntities {
    pub colliders: Vec<EntityCollider>,
    pub rows: Vec<GridRow>,
}

impl EntityColliders for ListedEntities {
    fn colliders(&self, query: Aabb, _mover: EntityUuid, out: &mut Vec<EntityCollider>) {
        out.extend(
            self.colliders
                .iter()
                .filter(|found| found.bounds.intersects(&query)),
        );
    }

    fn neighbours(&self, of: &GridRow, out: &mut Vec<GridRow>) {
        let bounds = of.bounds();
        out.extend(
            self.rows
                .iter()
                .filter(|row| row.bounds().intersects(&bounds)),
        );
    }
}
