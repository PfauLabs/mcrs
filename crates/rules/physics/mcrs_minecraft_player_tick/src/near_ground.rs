use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::Scratch;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::intersects;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_pose::Dimensions;

use crate::select_pose::{pose_bounds, pose_box_collides};

const GROUND_DISTANCE: f64 = 1.0;

#[must_use]
pub fn near_ground<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    entity: &QueryEntity,
    dimensions: Dimensions,
    scratch: &mut Scratch,
) -> bool {
    let mut lowered = pose_bounds(entity, dimensions);
    lowered.min.y -= GROUND_DISTANCE;
    !pose_box_collides(view, entity, dimensions, scratch)
        && intersects(view, entity, lowered, &mut scratch.entities)
}
