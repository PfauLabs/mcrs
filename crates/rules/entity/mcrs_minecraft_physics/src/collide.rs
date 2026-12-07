use glam::DVec3;

use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_shape::Axis;
use mcrs_minecraft_collision_shape::COLLISION;
use mcrs_minecraft_collision_shape::Collider;
use mcrs_minecraft_collision_shape::CollisionTable;

#[must_use]
pub fn collide(table: &CollisionTable, colliders: &[Collider], bounds: Aabb, d: DVec3) -> DVec3 {
    if colliders.is_empty() {
        return d;
    }
    let order = if d.x.abs() < d.z.abs() {
        [Axis::Y, Axis::Z, Axis::X]
    } else {
        [Axis::Y, Axis::X, Axis::Z]
    };
    let mut moved = bounds;
    let mut resolved = DVec3::ZERO;
    for axis in order {
        let requested = axis.of(d);
        if requested == 0.0 {
            continue;
        }
        let clipped = clip_all(table, colliders, axis, &moved, requested);
        resolved = axis.with(resolved, clipped);
        moved = moved.translate(axis.with(DVec3::ZERO, clipped));
    }
    resolved
}

fn clip_all(
    table: &CollisionTable,
    colliders: &[Collider],
    axis: Axis,
    mover: &Aabb,
    t: f64,
) -> f64 {
    let mut distance = t;
    for collider in colliders {
        if distance.abs() < COLLISION {
            return 0.0;
        }
        distance = collider.clip(table, axis, mover, distance);
    }
    distance
}
