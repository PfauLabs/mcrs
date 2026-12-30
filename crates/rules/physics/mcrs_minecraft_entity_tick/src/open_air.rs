use glam::DVec3;
use mcrs_voxel::SectionPos;

use crate::MovePath;
use crate::Moving;
use crate::RestState;
use mcrs_minecraft_collision_query::EntityCollider;
use mcrs_minecraft_collision_query::EntityColliders;
use mcrs_minecraft_collision_query::View;
use mcrs_minecraft_collision_query::entity_colliders;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_collision_world::CollisionSection;
use mcrs_minecraft_collision_world::CollisionWorld;
use mcrs_minecraft_collision_world::QueryEntity;
use mcrs_minecraft_collision_world::SectionLookup;
use mcrs_minecraft_collision_world::floor_block;
use mcrs_minecraft_motion_state::FluidContact;

#[must_use]
pub fn in_open_air<W: CollisionWorld, B: EntityColliders>(
    view: View<'_, W, B>,
    moving: &Moving<'_>,
    scratch_entities: &mut Vec<EntityCollider>,
) -> bool {
    let row = moving.kind;
    let body = &*moving.body;
    if row.category.is_living()
        || body.flags.on_ground
        || body.stuck != DVec3::ZERO
        || !matches!(moving.rest, RestState::Awake | RestState::Candidate(_))
    {
        return false;
    }
    let gravity = if moving.no_gravity { 0.0 } else { row.gravity };
    let d = DVec3::new(body.velocity.x, body.velocity.y - gravity, body.velocity.z);
    let bounds = Aabb::of_entity(body.position, row.dimensions.width, row.dimensions.height);
    let zone = bounds.read_zone(d, 0.0);
    if !air_only(view.world, &zone) {
        return false;
    }
    if let Some(border) = view.world.border() {
        let margin = (zone.size().x.max(zone.size().z) + 2.0) * 2.0;
        if border.distance_inside(body.position) <= margin {
            return false;
        }
    }
    scratch_entities.clear();
    let entity_query = QueryEntity {
        key: moving.key,
        position: body.position,
        fall_distance: body.fall_distance,
        shift: false,
        powder_snow_solid: row.powder_snow_solid,
        walks_on_powder_snow: false,
    };
    entity_colliders(view.colliders, &entity_query, &zone, scratch_entities);
    scratch_entities.is_empty()
}

pub(crate) fn air_step(moving: &mut Moving<'_>) {
    let drag = f64::from(0.98_f32);
    let gravity = if moving.no_gravity {
        0.0
    } else {
        moving.kind.gravity
    };
    let body = &mut *moving.body;
    body.velocity.y -= gravity;
    let start = body.position;
    body.position += body.velocity;
    if body.position != start && body.velocity.y < 0.0 {
        body.fall_distance -= body.velocity.y;
    }
    body.velocity *= drag;
    body.flags.horizontal_collision = false;
    body.flags.minor_collision = false;
    body.flags.vertical_collision = false;
    body.flags.below_collision = false;
    body.flags.on_ground = false;
    body.support = None;
    body.support_missed = false;
    body.fluid = FluidContact::default();
    *moving.last_path = MovePath {
        start,
        end: body.position,
    };
}

fn air_only<W: CollisionWorld>(world: &W, zone: &Aabb) -> bool {
    let low = zone
        .min
        .to_array()
        .map(|value| floor_block(value - 1.0e-7) - 1);
    let high = zone
        .max
        .to_array()
        .map(|value| floor_block(value + 1.0e-7) + 1);
    let [x0, y0, z0] = low.map(|value| value >> 4);
    let [x1, y1, z1] = high.map(|value| value >> 4);
    for sy in y0..=y1 {
        for sz in z0..=z1 {
            for sx in x0..=x1 {
                let clear = match world.section(SectionPos::new(sx, sy, sz)) {
                    SectionLookup::Loaded(section) => {
                        section.masks().is_some_and(|masks| masks.air_only)
                    }
                    SectionLookup::Outside => true,
                    SectionLookup::Unloaded => false,
                };
                if !clear {
                    return false;
                }
            }
        }
    }
    true
}
