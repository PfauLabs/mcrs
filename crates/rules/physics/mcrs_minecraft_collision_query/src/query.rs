use core::ops::ControlFlow;
use glam::DVec3;

use crate::EntityColliders;
use crate::View;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::Collider;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_collision_world::ShapeContext;
use mcrs_minecraft_collision_world::scan;

#[must_use]
pub fn intersects<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    entity: &QueryEntity,
    bounds: Aabb,
    entities: &mut Vec<Aabb>,
) -> bool {
    entities.clear();
    entity_colliders(view.colliders, entity, &bounds, entities);
    let table = &view.tables.collision;
    if entities
        .iter()
        .any(|found| Collider::Entity(*found).intersects(table, &bounds))
    {
        return true;
    }
    if border_collider(view.world, entity, &bounds)
        .is_some_and(|border| border.intersects(table, &bounds))
    {
        return true;
    }
    let context = ShapeContext {
        entity,
        feet: entity.position.y,
    };
    scan(view.world, table, &context, &bounds, |_| {
        ControlFlow::Break(())
    })
    .is_break()
}

pub fn entity_colliders<B: EntityColliders>(
    colliders: &B,
    entity: &QueryEntity,
    query: &Aabb,
    out: &mut Vec<Aabb>,
) {
    if query.size().element_sum() / 3.0 < COLLISION {
        return;
    }
    colliders.colliders(query.inflate(DVec3::splat(COLLISION)), entity.key, out);
}

pub(crate) fn border_collider<W: CollisionWorld>(
    world: &W,
    entity: &QueryEntity,
    query: &Aabb,
) -> Option<Collider> {
    let border = world.border()?;
    let size = query.size();
    let margin = size.x.abs().max(size.z.abs()).max(1.0);
    let near = border.distance_inside(entity.position) < 2.0 * margin
        && border.contains_with_margin(entity.position, margin);
    near.then(|| Collider::Border(border.region()))
}
