use core::ops::ControlFlow;
use glam::DVec3;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_voxel::BlockPos;
use mcrs_voxel::BlockStateId;

use crate::EntityColliders;
use crate::EntityCollider;
use crate::View;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::Collider;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_collision_world::QueryVariant;
use mcrs_minecraft_collision_world::ShapeContext;
use mcrs_minecraft_collision_world::scan;

pub fn query_colliders<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    entity: &QueryEntity,
    query: Aabb,
    feet: Option<f64>,
    variant: QueryVariant,
    out: &mut Vec<SourcedCollider>,
) {
    let mut entities = Vec::new();
    entity_colliders(view.colliders, entity, &query, &mut entities);
    out.extend(entities.iter().map(|found| SourcedCollider {
        collider: Collider::Entity(found.bounds),
        source: ColliderSource::Entity(found.id),
    }));
    if variant == QueryVariant::Collision
        && let Some(border) = border_collider(view.world, entity, &query)
    {
        out.push(SourcedCollider {
            collider: border,
            source: ColliderSource::Border,
        });
    }
    let context = ShapeContext {
        entity,
        feet: feet.unwrap_or(entity.position.y),
        variant,
    };
    let _ = scan(
        view.world,
        &view.tables.collision,
        &context,
        &query,
        |collider, state| {
            if let Collider::Block { at, .. } = collider {
                out.push(SourcedCollider {
                    collider,
                    source: ColliderSource::Block { pos: at, state },
                });
            }
            ControlFlow::Continue(())
        },
    );
}

#[must_use]
pub fn intersects<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    entity: &QueryEntity,
    bounds: Aabb,
    entities: &mut Vec<EntityCollider>,
) -> bool {
    entities.clear();
    entity_colliders(view.colliders, entity, &bounds, entities);
    let table = &view.tables.collision;
    if entities
        .iter()
        .any(|found| Collider::Entity(found.bounds).intersects(table, &bounds))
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
        variant: QueryVariant::Collision,
    };
    scan(view.world, table, &context, &bounds, |_, _| {
        ControlFlow::Break(())
    })
    .is_break()
}

pub fn entity_colliders<B: EntityColliders>(
    colliders: &B,
    entity: &QueryEntity,
    query: &Aabb,
    out: &mut Vec<EntityCollider>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColliderSource {
    Block { pos: BlockPos, state: BlockStateId },
    Entity(EntityId),
    Border,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourcedCollider {
    pub collider: Collider,
    pub source: ColliderSource,
}
